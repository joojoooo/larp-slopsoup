// Adapted from Thanos Larp v5.5.1 (GPL-3.0).
//! Intel XeSS in place of the title's FidelityFX upscaler: an alternative of [`crate::dlss`], beside DLSS and FSR.
//! The title's FidelityFX descriptions are read for what XeSS needs (colour, depth, motion vectors, output, jitter,
//! motion-vector scale, reset, render size) and handed to Intel's `libxess.dll` (`xess_path`, `bin\xess\`, or
//! `bin\`), which records into the title's host list where the dispatch stands. XeSS runs on any card with Shader
//! Model 6.4 (its DP4a path off Intel cards).
//!
//! XeSS fixes its output size and quality mode at init: the quality is picked to fit the dispatch's
//! render size. A dispatch outside the current input range or for another output size recreates the context. Inputs are stated and moved
//! as FSR's are ([`crate::fsr`]): read by compute shaders, the output written as unordered access.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::ID3D12Resource;
use windows::core::Interface;

use crate::object::This;

type Handle = *mut c_void;

#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Size {
    x: u32,
    y: u32,
}

/// `xess_d3d12_init_params_t`.
#[repr(C)]
struct InitParams {
    output: Size,
    quality: i32,
    flags: u32,
    creation_node_mask: u32,
    visible_node_mask: u32,
    buffer_heap: *mut c_void,
    buffer_heap_offset: u64,
    texture_heap: *mut c_void,
    texture_heap_offset: u64,
    pipeline_library: *mut c_void,
}

/// `xess_d3d12_execute_params_t`.
#[repr(C)]
struct ExecuteParams {
    color: *mut c_void,
    velocity: *mut c_void,
    depth: *mut c_void,
    exposure: *mut c_void,
    responsive: *mut c_void,
    output: *mut c_void,
    jitter: [f32; 2],
    exposure_scale: f32,
    reset: u32,
    input: Size,
    bases: [Size; 6],
    descriptor_heap: *mut c_void,
    descriptor_heap_offset: u32,
}

#[repr(C)]
#[derive(Default)]
struct Version {
    major: u16,
    minor: u16,
    patch: u16,
    reserved: u16,
}

const _: () = {
    assert!(std::mem::size_of::<InitParams>() == 64);
    assert!(std::mem::offset_of!(ExecuteParams, jitter) == 48);
    assert!(std::mem::offset_of!(ExecuteParams, descriptor_heap) == 120);
    assert!(std::mem::size_of::<ExecuteParams>() == 136);
};

const SUCCESS: i32 = 0;
/// `XESS_RESULT_WARNING_OLD_DRIVER`: works, says the driver is old.
const OLD_DRIVER: i32 = 2;

/// Quality modes from the most rendered to the least (`xess_quality_settings_t`) and their names.
const QUALITIES: [(i32, &str); 7] = [
    (106, "native AA"),
    (105, "ultra quality plus"),
    (104, "ultra quality"),
    (103, "quality"),
    (102, "balanced"),
    (101, "performance"),
    (100, "ultra performance"),
];

/// `xess_init_flags_t`.
const HIGH_RES_MV: u32 = 1 << 0;
const INVERTED_DEPTH: u32 = 1 << 1;
const LDR_INPUT_COLOR: u32 = 1 << 6;
const JITTERED_MV: u32 = 1 << 7;
const ENABLE_AUTOEXPOSURE: u32 = 1 << 8;

/// FidelityFX create flags read (`FFX_UPSCALE_ENABLE_*`).
const FFX_HDR: u32 = 1 << 0;
const FFX_DISPLAY_RESOLUTION_MV: u32 = 1 << 1;
const FFX_MV_JITTERED: u32 = 1 << 2;
const FFX_DEPTH_INVERTED: u32 = 1 << 3;
const FFX_AUTO_EXPOSURE: u32 = 1 << 5;

struct Api {
    create: unsafe extern "C" fn(*mut c_void, *mut Handle) -> i32,
    init: unsafe extern "C" fn(Handle, *const InitParams) -> i32,
    execute: unsafe extern "C" fn(Handle, *mut c_void, *const ExecuteParams) -> i32,
    destroy: unsafe extern "C" fn(Handle) -> i32,
    optimal: unsafe extern "C" fn(Handle, *const Size, i32, *mut Size, *mut Size, *mut Size) -> i32,
    velocity_scale: unsafe extern "C" fn(Handle, f32, f32) -> i32,
}

static API: OnceLock<Api> = OnceLock::new();
static PREPARED: OnceLock<Result<String, String>> = OnceLock::new();
static VERSION: OnceLock<String> = OnceLock::new();
/// The quality mode of the last context made.
static MODE: Mutex<Option<&'static str>> = Mutex::new(None);

/// Use the configured SDK folder, then the bundled XeSS folder if present, else the executable folder.
pub(crate) fn sdk_path(name: &str) -> Result<std::path::PathBuf, String> {
    let path = if let Some(folder) = larp_core::startup::read("xess_path")
        .ok()
        .map(|p| p.trim().to_owned())
        .filter(|p| !p.is_empty())
    {
        std::path::PathBuf::from(folder).join(name)
    } else {
        let exe = std::env::current_exe()
            .map_err(|e| format!("XeSS: executable path unavailable ({e})"))?;
        let bin = exe
            .parent()
            .ok_or("XeSS: executable has no parent directory")?;
        let nested = bin.join("xess");
        if nested.is_dir() {
            nested.join(name)
        } else {
            bin.join(name)
        }
    };
    path.canonicalize()
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// Loads XeSS Super Resolution and probes the host D3D12 device.
pub fn prepare() -> Result<String, String> {
    PREPARED.get_or_init(load).clone()
}

fn load() -> Result<String, String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::LibraryLoader::{
        GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW,
    };
    let path = sdk_path("libxess.dll")?;
    let w: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let path = path.display();
    // SAFETY: a terminated path; the altered search finds the DLL's own neighbours.
    let module = unsafe {
        LoadLibraryExW(
            w.as_ptr(),
            std::ptr::null_mut(),
            LOAD_WITH_ALTERED_SEARCH_PATH,
        )
    };
    if module.is_null() {
        return Err(format!("no XeSS library at {path}"));
    }
    let get = |name: &std::ffi::CStr| -> Result<usize, String> {
        // SAFETY: a loaded module and a terminated name.
        unsafe { GetProcAddress(module, name.as_ptr().cast()) }
            .map(|f| f as usize)
            .ok_or_else(|| format!("{path} has no {}", name.to_string_lossy()))
    };
    // SAFETY: the library's exports, of these signatures (`xess.h`, `xess_d3d12.h`).
    let api = unsafe {
        Api {
            create: std::mem::transmute::<usize, _>(get(c"xessD3D12CreateContext")?),
            init: std::mem::transmute::<usize, _>(get(c"xessD3D12Init")?),
            execute: std::mem::transmute::<usize, _>(get(c"xessD3D12Execute")?),
            destroy: std::mem::transmute::<usize, _>(get(c"xessDestroyContext")?),
            optimal: std::mem::transmute::<usize, _>(get(c"xessGetOptimalInputResolution")?),
            velocity_scale: std::mem::transmute::<usize, _>(get(c"xessSetVelocityScale")?),
        }
    };
    let mut v = Version::default();
    // SAFETY: the export of this signature and room for its answer.
    let got = unsafe {
        std::mem::transmute::<usize, unsafe extern "C" fn(*mut Version) -> i32>(get(
            c"xessGetVersion",
        )?)(&mut v)
    };
    let version = if got == SUCCESS {
        format!("{}.{}.{}", v.major, v.minor, v.patch)
    } else {
        "?".to_owned()
    };
    let host = crate::host::host().ok_or("no host D3D12 device")?;
    let mut probe = std::ptr::null_mut();
    // SAFETY: the live device and a writable context output.
    let supported = unsafe { (api.create)(host.device.as_raw(), &mut probe) };
    if !probe.is_null() {
        // SAFETY: returned by the SDK and never used by a list.
        unsafe { (api.destroy)(probe) };
    }
    if !matches!(supported, SUCCESS | OLD_DRIVER) || probe.is_null() {
        return Err(format!("XeSS rejected the host device ({supported})"));
    }
    let _ = VERSION.set(version.clone());
    let _ = API.set(api);
    Ok(format!("XeSS {version} at {path}"))
}

/// XeSS can answer: [`prepare`] loaded it.
pub fn ready() -> bool {
    PREPARED.get().is_some_and(Result::is_ok)
}

/// The library's version, once loaded.
pub fn version() -> Option<String> {
    VERSION.get().cloned()
}

/// The quality mode of the last context made ("quality", "balanced", ...).
pub fn mode() -> Option<&'static str> {
    *MODE.lock().unwrap_or_else(|e| e.into_inner())
}

/// A made and initialised XeSS context, destroyed when the last share goes (the title's context's, and each host
/// list's that recorded a dispatch of it).
struct Runtime {
    state: Mutex<(Handle, [f32; 2])>,
    output: Size,
    input_range: Option<(Size, Size)>,
    input: Size,
}

// SAFETY: XeSS's handle, used under its lock.
unsafe impl Send for Runtime {}
// SAFETY: as above.
unsafe impl Sync for Runtime {}

impl Drop for Runtime {
    fn drop(&mut self) {
        let Some(api) = API.get() else { return };
        let handle = self.state.get_mut().unwrap_or_else(|e| e.into_inner()).0;
        // SAFETY: a context XeSS made, used by nothing still to run.
        unsafe { (api.destroy)(handle) };
    }
}

/// The XeSS side of a context the title made.
pub(crate) struct Context {
    flags: u32,
    max_render: [u32; 2],
    runtime: Mutex<Option<Arc<Runtime>>>,
}

static EVALUATED: AtomicU64 = AtomicU64::new(0);
static FAILED: AtomicU64 = AtomicU64::new(0);

/// The context for the title's FidelityFX creation flags and largest render size; XeSS itself is made at the first
/// dispatch, for its output size.
pub(crate) fn create(flags: u32, max_render: [u32; 2]) -> Context {
    Context {
        flags,
        max_render,
        runtime: Mutex::new(None),
    }
}

/// Makes and initialises XeSS for `output`: the quality mode whose input range holds the largest render size.
fn make(ctx: &Context, output: Size, actual: [u32; 2]) -> Option<Arc<Runtime>> {
    let api = API.get()?;
    let host = crate::host::host()?;
    let mut handle: Handle = std::ptr::null_mut();
    // SAFETY: the host device and room for the handle.
    let made = unsafe { (api.create)(host.device.as_raw(), &mut handle) };
    if made != SUCCESS && made != OLD_DRIVER || handle.is_null() {
        tracing::error!(result = made, "XeSS: the context could not be made");
        return None;
    }
    let render = Size {
        x: actual[0],
        y: actual[1],
    };
    let range = |q: i32| {
        let (mut best, mut least, mut most) = (Size::default(), Size::default(), Size::default());
        // SAFETY: a made context and room for the answers.
        let r = unsafe { (api.optimal)(handle, &output, q, &mut best, &mut least, &mut most) };
        (r == SUCCESS).then_some((least, most))
    };
    // The first mode (most rendered first) whose range holds the render size; else by the ratio alone.
    let ratio = f64::from(output.x) / f64::from(render.x);
    let (quality, name) = QUALITIES
        .into_iter()
        .find(|&(q, _)| range(q).is_some_and(|r| contains(r, render)))
        .unwrap_or_else(|| {
            let by_ratio = [1.0, 1.2, 1.3, 1.5, 1.7, 2.0, 3.0];
            let i = by_ratio
                .iter()
                .enumerate()
                .min_by(|a, b| (a.1 - ratio).abs().total_cmp(&(b.1 - ratio).abs()))
                .map_or(5, |(i, _)| i);
            QUALITIES[i]
        });
    let f = ctx.flags;
    let mut flags = 0;
    if f & FFX_DISPLAY_RESOLUTION_MV != 0 {
        flags |= HIGH_RES_MV;
    }
    if f & FFX_DEPTH_INVERTED != 0 {
        flags |= INVERTED_DEPTH;
    }
    if f & FFX_MV_JITTERED != 0 {
        flags |= JITTERED_MV;
    }
    if f & FFX_HDR == 0 {
        flags |= LDR_INPUT_COLOR;
    }
    // No exposure texture is passed; XeSS's own auto exposure when the title asked FSR for it, else none.
    if f & FFX_AUTO_EXPOSURE != 0 {
        flags |= ENABLE_AUTOEXPOSURE;
    }
    let init = InitParams {
        output,
        quality,
        flags,
        creation_node_mask: 0,
        visible_node_mask: 0,
        buffer_heap: std::ptr::null_mut(),
        buffer_heap_offset: 0,
        texture_heap: std::ptr::null_mut(),
        texture_heap_offset: 0,
        pipeline_library: std::ptr::null_mut(),
    };
    // SAFETY: a made context and a full description (XeSS makes its own heaps and pipelines).
    let r = unsafe { (api.init)(handle, &init) };
    if r != SUCCESS && r != OLD_DRIVER {
        tracing::error!(
            result = r,
            quality = name,
            "XeSS: the context could not be initialised"
        );
        // SAFETY: the context made above.
        unsafe { (api.destroy)(handle) };
        return None;
    }
    *MODE.lock().unwrap_or_else(|e| e.into_inner()) = Some(name);
    tracing::info!(
        version = VERSION.get().map_or("?", String::as_str),
        quality = name,
        output = format_args!("{}x{}", output.x, output.y),
        max_render = format_args!("{}x{}", ctx.max_render[0], ctx.max_render[1]),
        flags = format_args!("{flags:#x}"),
        "XeSS: the upscaler context made"
    );
    Some(Arc::new(Runtime {
        state: Mutex::new((handle, [f32::NAN; 2])),
        output,
        input_range: range(quality),
        input: render,
    }))
}

fn contains((least, most): (Size, Size), input: Size) -> bool {
    (least.x..=most.x).contains(&input.x) && (least.y..=most.y).contains(&input.y)
}

#[test]
fn xess_input_range_checks_both_axes() {
    let range = (Size { x: 640, y: 360 }, Size { x: 1280, y: 720 });
    assert!(contains(range, Size { x: 1280, y: 720 }));
    assert!(!contains(range, Size { x: 1280, y: 721 }));
    assert!(!contains(range, Size { x: 639, y: 720 }));
}

/// `xess_jitter=negate`: the jitter passed with its sign flipped (if the picture shimmers).
fn negate_jitter() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| larp_core::startup::read("xess_jitter").as_deref() == Ok("negate"))
}

fn raw(r: Option<&ID3D12Resource>) -> *mut c_void {
    r.map_or(std::ptr::null_mut(), Interface::as_raw)
}

/// The title's `ffxDispatchDescUpscale` (its layout: `crate::fsr`'s `DispatchUpscale`) evaluated by XeSS on the
/// title's host list.
pub(crate) fn dispatch(ctx: &Context, desc: *const u8, title_list: This) -> u32 {
    const FFX_OK: u32 = 0;
    const FFX_ERROR: u32 = 1;
    let _zone = larp_tracy::zone!("upscaler: XeSS dispatch");
    let Some(api) = API.get() else {
        return FFX_ERROR;
    };
    let read = |o: usize| -> usize {
        // SAFETY: a field of the title's description.
        unsafe { desc.add(o).cast::<usize>().read_unaligned() }
    };
    let f32_at = |o: usize| -> f32 {
        // SAFETY: as above.
        unsafe { desc.add(o).cast::<f32>().read_unaligned() }
    };
    let u32_at = |o: usize| -> u32 {
        // SAFETY: as above.
        unsafe { desc.add(o).cast::<u32>().read_unaligned() }
    };
    // Colour, depth, motion vectors, exposure, reactive, transparency, output (0x30 bytes each from 0x18).
    let named: [This; 7] = std::array::from_fn(|i| read(0x18 + i * 0x30) as This);
    let states: [u32; 7] = std::array::from_fn(|i| u32_at(0x18 + i * 0x30 + 0x28));
    let mut jitter = [f32_at(0x168), f32_at(0x16C)];
    if negate_jitter() {
        jitter = [-jitter[0], -jitter[1]];
    }
    let scale = [f32_at(0x170), f32_at(0x174)];
    let render = [u32_at(0x178), u32_at(0x17C)];
    let upscale = [u32_at(0x180), u32_at(0x184)];
    // SAFETY: a byte of the title's description.
    let reset = unsafe { desc.add(0x198).read() } != 0;
    if render.contains(&0) || upscale.contains(&0) || !scale.into_iter().all(f32::is_finite) {
        return FFX_ERROR;
    }
    let output = Size {
        x: upscale[0],
        y: upscale[1],
    };
    let input = Size {
        x: render[0],
        y: render[1],
    };
    let (runtime, changed) = {
        let mut held = ctx.runtime.lock().unwrap_or_else(|e| e.into_inner());
        let changed = held.as_ref().is_none_or(|r| {
            r.output != output
                || (r.input != input && !r.input_range.is_some_and(|range| contains(range, input)))
        });
        if changed {
            *held = make(ctx, output, render);
        }
        (held.clone(), changed)
    };
    let Some(runtime) = runtime else {
        return FFX_ERROR;
    };
    let mut code = FFX_ERROR;
    crate::list::with_state(title_list, |list, state| {
        // Inputs read by compute shaders, the output written: one stated otherwise is moved for the call and back.
        const COMPUTE_READ: u32 = 1 << 2;
        const UNORDERED: u32 = 1 << 1;
        const OUTPUT: usize = 6;
        let used = [0, 1, 2, OUTPUT];
        let needs = |i: usize| if i == OUTPUT { UNORDERED } else { COMPUTE_READ };
        let legacy = |s: u32| -> u32 {
            [
                (UNORDERED, 0x8),
                (COMPUTE_READ, 0x40),
                (1 << 3, 0x80),
                (1 << 4, 0x800),
                (1 << 5, 0x400),
                (1 << 8, 0x4),
                (1 << 9, 0x10),
            ]
            .iter()
            .filter(|(b, _)| s & b != 0)
            .fold(0, |a, (_, l)| a | l)
        };
        let moved: Vec<(usize, u32, u32)> = used
            .into_iter()
            .filter(|&i| {
                !named[i].is_null()
                    && crate::resource::host_side(named[i]).is_some()
                    && states[i] & needs(i) == 0
            })
            .map(|i| (i, legacy(states[i]), legacy(needs(i))))
            .collect();
        for &(i, from, to) in &moved {
            crate::barriers::title_transition(list, named[i] as usize, u32::MAX, from, to);
        }
        let host: [Option<&ID3D12Resource>; 4] = [
            crate::dlss::input_resource(list, named[0]),
            crate::dlss::input_resource(list, named[1]),
            crate::dlss::input_resource(list, named[2]),
            crate::dlss::output_resource(list, named[OUTPUT]),
        ];
        let mut result = None;
        if host.iter().all(Option::is_some) {
            let params = ExecuteParams {
                color: raw(host[0]),
                velocity: raw(host[2]),
                depth: raw(host[1]),
                exposure: std::ptr::null_mut(),
                responsive: std::ptr::null_mut(),
                output: raw(host[3]),
                jitter,
                exposure_scale: 1.0,
                reset: u32::from(reset || changed),
                input: Size {
                    x: render[0],
                    y: render[1],
                },
                bases: [Size::default(); 6],
                descriptor_heap: std::ptr::null_mut(),
                descriptor_heap_offset: 0,
            };
            let mut sdk = runtime.state.lock().unwrap_or_else(|e| e.into_inner());
            // SAFETY: a made context, an open host list and live host resources.
            result = Some(unsafe {
                let configured = if sdk.1 != scale {
                    (api.velocity_scale)(sdk.0, scale[0], scale[1])
                } else {
                    SUCCESS
                };
                if configured == SUCCESS {
                    sdk.1 = scale;
                    (api.execute)(sdk.0, list.list.as_raw(), &params)
                } else {
                    configured
                }
            });
        } else {
            static SAID: AtomicBool = AtomicBool::new(false);
            if !SAID.swap(true, Relaxed) {
                tracing::warn!(
                    "XeSS: a dispatch recorded nothing; a resource the title named has no host copy (said once)"
                );
            }
        }
        for &(i, from, to) in &moved {
            crate::barriers::title_transition(list, named[i] as usize, u32::MAX, to, from);
        }
        let Some(result) = result else { return };
        // XeSS set descriptor heaps and a pipeline of its own on the list.
        state.after_foreign(list);
        list.hold(Box::new(runtime.clone()));
        if result != SUCCESS {
            FAILED.fetch_add(1, Relaxed);
            static SAID: AtomicBool = AtomicBool::new(false);
            if !SAID.swap(true, Relaxed) {
                tracing::error!(
                    result,
                    "XeSS: a dispatch failed; the upscaled picture is not written (said once; counted)"
                );
            }
            return;
        }
        EVALUATED.fetch_add(1, Relaxed);
        code = FFX_OK;
        // The frame's inputs for the frame generated at its present.
        crate::dlssfg::dispatched(
            list,
            title_list,
            &crate::dlssfg::Dispatched {
                depth: named[1],
                vectors: named[2],
                render,
                upscale,
                vectors_scale: scale,
                jitter,
                reset: reset || changed,
                planes: [f32_at(0x19C), f32_at(0x1A0)],
                fov: f32_at(0x1A4),
                depth_inverted: ctx.flags & FFX_DEPTH_INVERTED != 0,
                vectors_jittered: ctx.flags & FFX_MV_JITTERED != 0,
                vectors_at_output: ctx.flags & FFX_DISPLAY_RESOLUTION_MV != 0,
            },
        );
    });
    code
}
