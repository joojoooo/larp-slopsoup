// Adapted from Thanos Larp v5.5.1 (GPL-3.0).
//! Intel XeSS frame generation (F10 `frame_generator = xess` with `frame_generation = 2x..4x`, or
//! `xess_fg=<2..4>`, within what the card offers) from Intel's `libxess_fg.dll` and `libxell.dll` in
//! `xess_path`, `bin\xess\`, or `bin\`. Unlike [`crate::dlssfg`], whose own pacer shows the frames it
//! generates, XeSS FG is a swap chain: Intel's proxy is made in place of ours ([`swap_chain`]) and generates and
//! paces the frames itself at each present. It needs Intel's latency library (XeLL) beside it, whose markers carry
//! each frame's present id.
//!
//! Each frame's inputs are the ones the upscaler's dispatch gives frame generation ([`crate::dlssfg::dispatched`]:
//! our copies of its depth and motion vectors, its jitter and motion-vector scale, the camera), tagged on the list
//! that copies the frame into the back buffer ([`tag`]), with the picture before the title's interface planes as the
//! HUD-less picture: the interface is kept out of the generated frames. Works with any upscaler of the layer's (FSR,
//! XeSS, DLSS), not with the title's own (no dispatch of ours gives the inputs).

use std::ffi::{CStr, c_char, c_void};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D12::{
    D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATES, ID3D12CommandQueue, ID3D12Device,
    ID3D12Resource,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_SWAP_CHAIN_DESC1, IDXGIFactory2, IDXGISwapChain3, IDXGISwapChain4,
};
use windows::core::{GUID, Interface};

type Handle = *mut c_void;
type LogFn = unsafe extern "C" fn(*const c_char, u32, *mut c_void);

const SUCCESS: i32 = 0;
// xefg_swapchain.h, xefg_swapchain_d3d12.h, xell.h (XeSS SDK 3.0).
const INIT_INVERTED_DEPTH: u32 = 1 << 0;
const INIT_HIGH_RES_MV: u32 = 1 << 2;
const INIT_JITTERED_MV: u32 = 1 << 4;
const RES_HUDLESS_COLOR: u32 = 0;
const RES_DEPTH: u32 = 1;
const RES_MOTION_VECTOR: u32 = 2;
const RV_ONLY_NOW: u32 = 1;
const UI_MODE_BACKBUFFER_HUDLESS: u32 = 4;
const LOG_WARNING: u32 = 2;
const XELL_SIMULATION_START: u32 = 0;
const XELL_SIMULATION_END: u32 = 1;
const XELL_RENDERSUBMIT_START: u32 = 2;
const XELL_RENDERSUBMIT_END: u32 = 3;
const XELL_PRESENT_START: u32 = 4;
const XELL_PRESENT_END: u32 = 5;

#[repr(C)]
struct InitParams {
    application_swap_chain: *mut c_void,
    init_flags: u32,
    max_interpolated_frames: u32,
    creation_node_mask: u32,
    visible_node_mask: u32,
    temp_buffer_heap: *mut c_void,
    buffer_heap_offset: u64,
    temp_texture_heap: *mut c_void,
    texture_heap_offset: u64,
    pipeline_library: *mut c_void,
    ui_mode: u32,
}

#[repr(C)]
struct ResourceData {
    kind: u32,
    validity: u32,
    base: [u32; 2],
    size: [u32; 2],
    resource: *mut c_void,
    incoming_state: i32,
}

#[repr(C)]
struct FrameConstants {
    view: [f32; 16],
    projection: [f32; 16],
    jitter: [f32; 2],
    motion_scale: [f32; 2],
    reset_history: u32,
    frame_render_time: f32,
}

#[repr(C)]
#[derive(Default)]
struct PresentStatus {
    frames_presented: u32,
    frame_gen_result: i32,
    is_frame_gen_enabled: u32,
}

#[repr(C)]
#[derive(Default)]
struct Properties {
    required_descriptor_count: u32,
    temp_buffer_heap_size: u64,
    temp_texture_heap_size: u64,
    constant_buffer_size: u64,
    max_supported_interpolations: u32,
}

#[repr(C)]
#[derive(Default)]
struct Version {
    major: u16,
    minor: u16,
    patch: u16,
    reserved: u16,
}

#[repr(C)]
struct SleepParams {
    minimum_interval_us: u32,
    bits: u32,
}

const _: () = {
    assert!(size_of::<InitParams>() == 72);
    assert!(size_of::<ResourceData>() == 40);
    assert!(size_of::<FrameConstants>() == 152);
    assert!(size_of::<Properties>() == 40);
};

struct Api {
    create: unsafe extern "C" fn(*mut c_void, *mut Handle) -> i32,
    destroy: unsafe extern "C" fn(Handle) -> i32,
    xell_destroy: unsafe extern "C" fn(Handle) -> i32,
    set_logging: unsafe extern "C" fn(Handle, u32, LogFn, *mut c_void) -> i32,
    set_latency: unsafe extern "C" fn(Handle, Handle) -> i32,
    init_from_desc: unsafe extern "C" fn(
        Handle,
        HWND,
        *const DXGI_SWAP_CHAIN_DESC1,
        *const c_void,
        *mut c_void,
        *mut c_void,
        *const InitParams,
    ) -> i32,
    swap_chain_ptr: unsafe extern "C" fn(Handle, *const GUID, *mut *mut c_void) -> i32,
    properties: unsafe extern "C" fn(Handle, *mut Properties) -> i32,
    set_interpolated: unsafe extern "C" fn(Handle, u32) -> i32,
    set_enabled: unsafe extern "C" fn(Handle, u32) -> i32,
    tag_resource: unsafe extern "C" fn(Handle, *mut c_void, u32, *const ResourceData) -> i32,
    tag_constants: unsafe extern "C" fn(Handle, u32, *const FrameConstants) -> i32,
    set_present_id: unsafe extern "C" fn(Handle, u32) -> i32,
    last_status: unsafe extern "C" fn(Handle, *mut PresentStatus) -> i32,
    xell_create: unsafe extern "C" fn(*mut c_void, *mut Handle) -> i32,
    xell_sleep_mode: unsafe extern "C" fn(Handle, *const SleepParams) -> i32,
    xell_marker: unsafe extern "C" fn(Handle, u32, u32) -> i32,
    xell_sleep: unsafe extern "C" fn(Handle, u32) -> i32,
}

static API: OnceLock<Result<Api, String>> = OnceLock::new();
static VERSION: OnceLock<String> = OnceLock::new();

/// The multiplier asked for (`xess_fg`: 2 to 4; anything else: not pinned by env).
fn env_multiplier() -> Option<u32> {
    static ASKED: OnceLock<Option<u32>> = OnceLock::new();
    *ASKED.get_or_init(|| {
        larp_core::startup::read("xess_fg").ok().map(|v| multiplier(Some(&v)))
    })
}

fn multiplier(value: Option<&str>) -> u32 {
    value
        .and_then(|v| v.trim().trim_end_matches(['x', 'X']).parse().ok())
        .filter(|n| (2..=4).contains(n))
        .unwrap_or(0)
}

#[test]
fn xefg_multiplier_is_opt_in_and_bounded() {
    for value in [None, Some("0"), Some("1"), Some("5x"), Some("on")] {
        assert_eq!(multiplier(value), 0);
    }
    assert_eq!(multiplier(Some(" 2X ")), 2);
    assert_eq!(multiplier(Some("4")), 4);
}

/// Effective multiplier from `xess_fg`, else the F10 settings when `frame_generator = xess`.
pub(crate) fn desired_multiplier() -> u32 {
    match env_multiplier() {
        Some(n) => n,
        None => crate::dlssfg::xess_fg_multiplier(),
    }
}

/// XeSS frame generation is asked for in this run (for swap-chain proxy creation).
pub(crate) fn requested() -> bool {
    desired_multiplier() > 0
}

/// Whether XeSS FG's proxy is live or requested with an active multiplier (so the upscaler gathers inputs).
pub(crate) fn active_for_inputs() -> bool {
    (on() || requested()) && desired_multiplier() > 0
}

/// Whether the required XeSS FG SDK libraries can be found on disk.
pub(crate) fn dlls_present() -> bool {
    crate::xess::sdk_path("libxess_fg.dll").is_ok() && crate::xess::sdk_path("libxell.dll").is_ok()
}

/// The frames shown to each of the title's while XeSS FG generates now (0: not generating).
static SHOWN_EACH: AtomicU32 = AtomicU32::new(0);
static GENERATED: AtomicU64 = AtomicU64::new(0);
static MAX_SUPPORTED: AtomicU32 = AtomicU32::new(0);

/// For the overlay: XeSS FG's multiplier while it generates (0/1: inactive).
pub(crate) fn shown_per_frame() -> u32 {
    SHOWN_EACH.load(Relaxed)
}

pub(crate) fn max_multiplier() -> u32 {
    MAX_SUPPORTED.load(Relaxed).saturating_add(1)
}

fn load() -> Result<Api, String> {
    use windows_sys::Win32::System::LibraryLoader::{
        GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW,
    };
    let open = |name: &str| -> Result<_, String> {
        use std::os::windows::ffi::OsStrExt;
        let path = crate::xess::sdk_path(name)?;
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: a terminated path.
        let module =
            unsafe { LoadLibraryExW(wide.as_ptr(), null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH) };
        if module.is_null() {
            Err(format!("no {}", path.display()))
        } else {
            Ok(module)
        }
    };
    let xell = open("libxell.dll")?;
    let fg = open("libxess_fg.dll")?;
    let find = |m, name: &CStr| -> Result<usize, String> {
        // SAFETY: a loaded module and a terminated name.
        unsafe { GetProcAddress(m, name.as_ptr().cast()) }
            .map(|f| f as usize)
            .ok_or_else(|| format!("no {}", name.to_string_lossy()))
    };
    macro_rules! f {
        ($m:expr, $n:literal) => {
            // SAFETY: the SDK's export of the field's signature.
            unsafe { std::mem::transmute::<usize, _>(find($m, $n)?) }
        };
    }
    let mut v = Version::default();
    let get_version: unsafe extern "C" fn(*mut Version) -> i32 = f!(fg, c"xefgSwapChainGetVersion");
    // SAFETY: room for the answer.
    if unsafe { get_version(&mut v) } == SUCCESS {
        let _ = VERSION.set(format!("{}.{}.{}", v.major, v.minor, v.patch));
    }
    Ok(Api {
        create: f!(fg, c"xefgSwapChainD3D12CreateContext"),
        destroy: f!(fg, c"xefgSwapChainDestroy"),
        xell_destroy: f!(xell, c"xellDestroyContext"),
        set_logging: f!(fg, c"xefgSwapChainSetLoggingCallback"),
        set_latency: f!(fg, c"xefgSwapChainSetLatencyReduction"),
        init_from_desc: f!(fg, c"xefgSwapChainD3D12InitFromSwapChainDesc"),
        swap_chain_ptr: f!(fg, c"xefgSwapChainD3D12GetSwapChainPtr"),
        properties: f!(fg, c"xefgSwapChainGetProperties"),
        set_interpolated: f!(fg, c"xefgSwapChainSetNumInterpolatedFrames"),
        set_enabled: f!(fg, c"xefgSwapChainSetEnabled"),
        tag_resource: f!(fg, c"xefgSwapChainD3D12TagFrameResource"),
        tag_constants: f!(fg, c"xefgSwapChainTagFrameConstants"),
        set_present_id: f!(fg, c"xefgSwapChainSetPresentId"),
        last_status: f!(fg, c"xefgSwapChainGetLastPresentStatus"),
        xell_create: f!(xell, c"xellD3D12CreateContext"),
        xell_sleep_mode: f!(xell, c"xellSetSleepMode"),
        xell_marker: f!(xell, c"xellAddMarkerData"),
        xell_sleep: f!(xell, c"xellSleep"),
    })
}

fn api() -> Option<&'static Api> {
    match API.get_or_init(load) {
        Ok(api) => Some(api),
        Err(why) => {
            static SAID: AtomicBool = AtomicBool::new(false);
            if !SAID.swap(true, Relaxed) {
                tracing::warn!(
                    why,
                    "XeSS frame generation: not loaded; frames are presented as they are"
                );
            }
            None
        }
    }
}

unsafe extern "C" fn log(message: *const c_char, level: u32, _: *mut c_void) {
    if message.is_null() {
        return;
    }
    // SAFETY: the SDK passes a terminated message for the call.
    let text = unsafe { CStr::from_ptr(message) }.to_string_lossy();
    if level >= 3 {
        tracing::warn!(%text, "XeSS frame generation");
    } else {
        tracing::info!(%text, "XeSS frame generation");
    }
}

/// The running context: XeSS FG's and XeLL's, the present id both carry, the flags it was made with.
pub(crate) struct Running {
    api: &'static Api,
    fg: Handle,
    xell: Handle,
    id: u32,
    flags: u32,
    enabled: bool,
    interpolated: u32,
    max_interpolated: u32,
    present_timing: PresentTiming,
}

// SAFETY: used under the presenter's lock, one thread at a time.
unsafe impl Send for Running {}

static LIVE: AtomicBool = AtomicBool::new(false);

pub(crate) fn on() -> bool {
    LIVE.load(Relaxed)
}

struct Timing {
    api: &'static Api,
    handle: usize,
    /// Frame numbers allocated before the proxy was ready belong to an older context.
    started_after: u64,
}

// The read lock keeps the handle alive through a call. Sleep may overlap
// submission and presentation for earlier frames, so readers must not block each other.
static TIMING: RwLock<Option<Timing>> = RwLock::new(None);
static SUBMITTED: AtomicU64 = AtomicU64::new(0);

fn with_timing(frame: u64, call: impl FnOnce(&Api, Handle, u32)) {
    if on() {
        let timing = TIMING.read().unwrap_or_else(|e| e.into_inner());
        if let Some(timing) = timing.as_ref().filter(|t| frame > t.started_after) {
            call(timing.api, timing.handle as Handle, frame as u32);
        }
    }
}

fn begin_simulation(api: &Api, xell: Handle, id: u32) {
    let _zone = larp_tracy::zone!("XeLL: sleep before simulation");
    // SAFETY: the live context is held through both calls. Sleep starts this ID.
    unsafe {
        (api.xell_sleep)(xell, id);
        (api.xell_marker)(xell, id, XELL_SIMULATION_START);
    }
}

pub(crate) fn simulation_start(frame: u64) {
    with_timing(frame, begin_simulation);
}

pub(crate) fn simulation_end(frame: u64) {
    // SAFETY: with_timing holds the live context through the call.
    with_timing(frame, |api, xell, id| unsafe {
        (api.xell_marker)(xell, id, XELL_SIMULATION_END);
    });
}

pub(crate) fn submit_begin(frame: u64, ticked: bool) {
    with_timing(frame, |api, xell, id| {
        if !ticked {
            // Menus and loading frames can reach the submit thread without a game tick.
            begin_simulation(api, xell, id);
            // SAFETY: with_timing holds the context. There is no simulation for this ID.
            unsafe {
                (api.xell_marker)(xell, id, XELL_SIMULATION_END);
            }
        }
        // SAFETY: with_timing holds the context. This ID has had its simulation start.
        unsafe {
            (api.xell_marker)(xell, id, XELL_RENDERSUBMIT_START);
        }
        SUBMITTED.store(frame, Relaxed);
    });
}

impl Drop for Running {
    fn drop(&mut self) {
        {
            let mut timing = TIMING.write().unwrap_or_else(|e| e.into_inner());
            if timing.as_ref().is_some_and(|t| t.handle == self.xell as usize) {
                *timing = None;
                LIVE.store(false, Relaxed);
                SUBMITTED.store(0, Relaxed);
                SHOWN_EACH.store(0, Relaxed);
            }
        }
        // SAFETY: the proxy has been released, and the presenter has drained its work.
        unsafe {
            if !self.fg.is_null() {
                (self.api.destroy)(self.fg);
            }
            if !self.xell.is_null() {
                (self.api.xell_destroy)(self.xell);
            }
        }
    }
}

/// Intel's proxy swap chain for `hwnd` in place of a plain one, when XeSS FG is asked for; `None` (asked for or
/// not) leaves the plain one to the caller. Depth inverted, motion vectors at render size without jitter: the
/// title's (1.0.2.1); a frame of another kind is presented without generation.
pub(crate) fn swap_chain(
    factory: &IDXGIFactory2,
    device: &ID3D12Device,
    queue: &ID3D12CommandQueue,
    hwnd: HWND,
    desc: &DXGI_SWAP_CHAIN_DESC1,
) -> Option<(IDXGISwapChain3, Running)> {
    let initial = desired_multiplier();
    if initial == 0 {
        return None;
    }
    let api = api()?;
    let mut r = Running {
        api,
        fg: null_mut(),
        xell: null_mut(),
        id: 0,
        flags: INIT_INVERTED_DEPTH,
        enabled: false,
        interpolated: 0,
        max_interpolated: 0,
        present_timing: PresentTiming::default(),
    };
    // SAFETY: the host device and room for the handle.
    if unsafe { (api.xell_create)(device.as_raw(), &mut r.xell) } != SUCCESS || r.xell.is_null() {
        tracing::warn!("XeSS frame generation: XeLL could not be made; presenting without it");
        return None;
    }
    // SAFETY: a made XeLL context. XeSS FG requires XeLL low latency mode.
    if unsafe {
        (api.xell_sleep_mode)(
            r.xell,
            &SleepParams {
                minimum_interval_us: 0,
                bits: 1,
            },
        )
    } != SUCCESS
    {
        tracing::warn!("XeSS frame generation: XeLL refused low latency mode");
        return None;
    }
    // SAFETY: as above.
    if unsafe { (api.create)(device.as_raw(), &mut r.fg) } < SUCCESS || r.fg.is_null() {
        tracing::warn!(
            "XeSS frame generation: not supported on this device; presenting without it"
        );
        return None;
    }
    let (fg, xell, flags) = (r.fg, r.xell, r.flags);
    let params = InitParams {
        application_swap_chain: null_mut(),
        init_flags: flags,
        // The most the card offers (a fixed number past it is refused: "invalid argument" off Intel cards, which
        // offer one); the multiplier asked is set below within it.
        max_interpolated_frames: u32::MAX,
        creation_node_mask: 0,
        visible_node_mask: 0,
        temp_buffer_heap: null_mut(),
        buffer_heap_offset: 0,
        temp_texture_heap: null_mut(),
        texture_heap_offset: 0,
        pipeline_library: null_mut(),
        ui_mode: UI_MODE_BACKBUFFER_HUDLESS,
    };
    let mut chain = null_mut();
    // SAFETY: live handles; the description, factory and queue outlive the call.
    let code = unsafe {
        (api.set_logging)(fg, LOG_WARNING, log, null_mut());
        let latency = (api.set_latency)(fg, xell);
        if latency != SUCCESS {
            tracing::warn!(latency, "XeSS frame generation: could not attach XeLL");
            return None;
        }
        let code = (api.init_from_desc)(
            fg,
            hwnd,
            desc,
            null(),
            queue.as_raw(),
            factory.as_raw(),
            &params,
        );
        if code == SUCCESS {
            (api.swap_chain_ptr)(fg, &IDXGISwapChain4::IID, &mut chain)
        } else {
            code
        }
    };
    if code != SUCCESS || chain.is_null() {
        tracing::warn!(
            code,
            "XeSS frame generation: its swap chain could not be made; presenting without it"
        );
        return None;
    }
    let mut props = Properties::default();
    // SAFETY: a made context and room for the answer.
    if unsafe { (api.properties)(fg, &mut props) } != SUCCESS
        || props.max_supported_interpolations == 0
    {
        tracing::warn!("XeSS frame generation: the SDK reported no supported interpolation count");
        if !chain.is_null() {
            // SAFETY: release the proxy reference returned by the SDK.
            drop(unsafe { IDXGISwapChain4::from_raw(chain) });
        }
        return None;
    }
    r.max_interpolated = props.max_supported_interpolations;
    MAX_SUPPORTED.store(r.max_interpolated, Relaxed);
    let interpolated = (initial - 1).min(r.max_interpolated);
    // SAFETY: as above.
    let proxy = unsafe { IDXGISwapChain4::from_raw(chain) }.cast().ok()?;
    if unsafe { (api.set_interpolated)(fg, interpolated) } != SUCCESS {
        tracing::warn!(
            interpolated,
            "XeSS frame generation: the SDK refused the multiplier"
        );
        return None;
    }
    r.interpolated = interpolated;
    tracing::info!(
        version = VERSION.get().map_or("?", String::as_str),
        asked = initial,
        most = r.max_interpolated + 1,
        multiplier = interpolated + 1,
        "XeSS frame generation: its swap chain presents"
    );
    let mut timing = TIMING.write().unwrap_or_else(|e| e.into_inner());
    *timing = Some(Timing {
        api,
        handle: xell as usize,
        started_after: crate::reflex::last_number(),
    });
    LIVE.store(true, Relaxed);
    Some((proxy, r))
}

/// Continue the frame the game submitted, or start a fresh ID for a repeated
/// present without a new submission and for the first present of a new proxy.
pub(crate) fn begin_frame(r: &mut Running, frame: u64) {
    let submitted = SUBMITTED.swap(0, Relaxed);
    if submitted != 0 && frame == submitted {
        r.id = frame as u32;
    } else {
        r.id = crate::reflex::number() as u32;
        begin_simulation(r.api, r.xell, r.id);
        // SAFETY: the presenter's live context; this ID has no game tick or origin event.
        unsafe {
            (r.api.xell_marker)(r.xell, r.id, XELL_SIMULATION_END);
            (r.api.xell_marker)(r.xell, r.id, XELL_RENDERSUBMIT_START);
        }
    }
}

/// Tags the frame about to be presented, on `list` (the one that copies it into the back buffer): its depth and
/// motion vectors, `hudless` (the picture before the interface planes, in `hudless_state`, `size`) and constants.
/// Without inputs (or if switched off live in F10) generation pauses.
pub(crate) fn tag(
    r: &mut Running,
    list: &crate::host::HostList,
    hudless: Option<(&ID3D12Resource, D3D12_RESOURCE_STATES)>,
    size: [u32; 2],
) {
    let api = r.api;
    let id = r.id;
    let mult = desired_multiplier();
    if mult < 2 {
        let _ = crate::dlssfg::take_for_xefg();
        set_enabled(api, r, false);
        return;
    }
    let want_interpolated = (mult - 1).min(r.max_interpolated);
    if want_interpolated != r.interpolated {
        // SAFETY: live XeSS FG context; changing count between presents.
        if unsafe { (api.set_interpolated)(r.fg, want_interpolated) } == SUCCESS {
            r.interpolated = want_interpolated;
            tracing::info!(multiplier = want_interpolated + 1, "XeSS frame generation: multiplier updated live");
        }
    }
    let input = crate::dlssfg::take_for_xefg();
    let (Some(input), Some((hudless, hudless_state))) = (input, hudless) else {
        COUNTS[NO_INPUTS].fetch_add(1, Relaxed);
        set_enabled(api, r, false);
        return;
    };
    let want = (if input.depth_inverted {
        INIT_INVERTED_DEPTH
    } else {
        0
    }) | (if input.vectors_jittered {
        INIT_JITTERED_MV
    } else {
        0
    }) | (if input.vectors_at_output {
        INIT_HIGH_RES_MV
    } else {
        0
    });
    if want != r.flags {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Relaxed) {
            tracing::warn!(
                made = r.flags,
                frame = want,
                "XeSS frame generation: the frame's motion vectors or depth are of another kind; presented as they are (said once)"
            );
        }
        set_enabled(api, r, false);
        return;
    }
    let tag = |kind: u32, res: &ID3D12Resource, size: [u32; 2]| {
        ResourceData {
            kind,
            validity: RV_ONLY_NOW,
            base: [0, 0],
            size,
            resource: res.as_raw(),
            incoming_state: D3D12_RESOURCE_STATE_COPY_SOURCE.0,
        }
    };
    let rest = crate::dlssfg::XEFG_INPUT_STATE;
    let resources = [(hudless, hudless_state), (&input.depth, rest), (&input.vectors, rest)];
    list.keep(hudless);
    list.keep(&input.depth);
    list.keep(&input.vectors);
    let (view, projection) = input.camera;
    let constants = FrameConstants {
        view,
        projection,
        jitter: input.jitter,
        motion_scale: input.vectors_scale,
        reset_history: u32::from(input.reset || !r.enabled),
        // Tag-to-tag time already includes the proxy's pacing of the prior
        // frame. Zero tells the SDK that an independent render time is unavailable.
        frame_render_time: 0.0,
    };
    let raw = list.list.as_raw();
    // Intel records copies of RV_ONLY_NOW inputs into this list. Give the
    // SDK the exact legacy COPY_SOURCE state, then restore each resource
    // to the state expected by its next producer, including on tag failure.
    // SAFETY: a live context and an open list; the list holds all three inputs.
    let code = unsafe {
        list.list.ResourceBarrier(&resources.map(|(resource, state)| {
            crate::host::transition(resource, state, D3D12_RESOURCE_STATE_COPY_SOURCE)
        }));
        let mut code = (api.tag_resource)(
            r.fg,
            raw,
            id,
            &tag(RES_DEPTH, &input.depth, input.render),
        );
        if code == SUCCESS {
            code = (api.tag_resource)(
                r.fg,
                raw,
                id,
                &tag(RES_MOTION_VECTOR, &input.vectors, input.vectors_size),
            );
        }
        if code == SUCCESS {
            code = (api.tag_resource)(
                r.fg,
                raw,
                id,
                &tag(RES_HUDLESS_COLOR, hudless, size),
            );
        }
        if code == SUCCESS {
            code = (api.tag_constants)(r.fg, id, &constants);
        }
        list.list.ResourceBarrier(&resources.map(|(resource, state)| {
            crate::host::transition(resource, D3D12_RESOURCE_STATE_COPY_SOURCE, state)
        }));
        code
    };
    if code != SUCCESS {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Relaxed) {
            tracing::warn!(
                code,
                "XeSS frame generation: a frame could not be tagged; presented as it is (said once)"
            );
        }
        set_enabled(api, r, false);
        return;
    }
    COUNTS[TAGGED].fetch_add(1, Relaxed);
    set_enabled(api, r, true);
}

/// For the status line ([`report`]): frames tagged, frames without the upscaler's inputs, presents, presents that
/// showed generated frames, and the last present's result and enabled flag from XeSS FG.
const TAGGED: usize = 0;
const NO_INPUTS: usize = 1;
const PRESENTS: usize = 2;
const WITH_GENERATED: usize = 3;
static COUNTS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
static LAST_RESULT: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
static LAST_ENABLED: AtomicU32 = AtomicU32::new(0);

#[derive(Default)]
struct PresentTiming {
    last_start: Option<Instant>,
    start_intervals: Vec<Duration>,
    call_durations: Vec<Duration>,
}

impl PresentTiming {
    fn record(&mut self, start: Instant, call: Duration, interpolated: bool) {
        if !interpolated {
            self.last_start = None;
            return;
        }
        if let Some(last) = self.last_start.replace(start) {
            self.start_intervals.push(start.duration_since(last));
            self.call_durations.push(call);
        }
    }

    fn report(&mut self) {
        let samples = self.start_intervals.len();
        if samples == 0 {
            return;
        }
        let [start_min, start_median, start_p95, start_max] = stats_ms(&mut self.start_intervals);
        let [call_min, call_median, call_p95, call_max] = stats_ms(&mut self.call_durations);
        tracing::info!(
            samples,
            "XeSS frame generation: between proxy calls {start_min:.1}/{start_median:.1}/{start_p95:.1}/{start_max:.1} ms; \
             inside Present {call_min:.1}/{call_median:.1}/{call_p95:.1}/{call_max:.1} ms (min, median, p95, max)"
        );
        self.start_intervals.clear();
        self.call_durations.clear();
    }
}

fn stats_ms(values: &mut [Duration]) -> [f64; 4] {
    values.sort_unstable();
    let last = values.len() - 1;
    [0, last.div_ceil(2), (last * 95 + 50) / 100, last].map(|i| values[i].as_secs_f64() * 1000.0)
}

/// Every 5 s while XeSS FG runs: what it was given and what it answered, so a "waiting" overlay says why.
fn report(timing: &mut PresentTiming) {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    match *last {
        Some(at) if now.duration_since(at) < std::time::Duration::from_secs(5) => return,
        None => {
            *last = Some(now);
            return;
        }
        _ => *last = Some(now),
    }
    drop(last);
    let [tagged, no_inputs, presents, with_generated] =
        COUNTS.each_ref().map(|c| c.swap(0, Relaxed));
    tracing::info!(
        presents,
        tagged,
        no_upscaler_inputs = no_inputs,
        with_generated,
        last_result = LAST_RESULT.load(Relaxed),
        reported_enabled = LAST_ENABLED.load(Relaxed),
        "XeSS frame generation: status over the last 5 s"
    );
    timing.report();
}

fn set_enabled(api: &Api, r: &mut Running, on: bool) {
    if r.enabled != on {
        // SAFETY: a live context.
        let result = unsafe { (api.set_enabled)(r.fg, u32::from(on)) };
        if result == SUCCESS {
            r.enabled = on;
        } else {
            tracing::warn!(
                result,
                on,
                "XeSS frame generation: enable state could not be changed"
            );
        }
        if !on {
            SHOWN_EACH.store(0, Relaxed);
        }
    }
}

/// Right before the present call: the frame's id handed to the swap chain.
pub(crate) fn before_present(r: &Running) {
    let api = r.api;
    // SAFETY: live contexts.
    unsafe {
        (api.xell_marker)(r.xell, r.id, XELL_RENDERSUBMIT_END);
        (api.set_present_id)(r.fg, r.id);
        (api.xell_marker)(r.xell, r.id, XELL_PRESENT_START);
    }
}

/// Right after the present call: what the present showed.
pub(crate) fn after_present(r: &mut Running, succeeded: bool, start: Instant, duration: Duration) {
    let api = r.api;
    let mut status = PresentStatus::default();
    // SAFETY: live contexts and room for the answer.
    unsafe {
        (api.xell_marker)(r.xell, r.id, XELL_PRESENT_END);
        if succeeded {
            (api.last_status)(r.fg, &mut status);
        }
    }
    COUNTS[PRESENTS].fetch_add(1, Relaxed);
    if status.frames_presented > 1 {
        COUNTS[WITH_GENERATED].fetch_add(1, Relaxed);
    }
    LAST_RESULT.store(status.frame_gen_result, Relaxed);
    LAST_ENABLED.store(status.is_frame_gen_enabled, Relaxed);
    r.present_timing.record(start, duration, status.frames_presented > 1);
    report(&mut r.present_timing);
    if r.enabled && status.frame_gen_result < 0 {
        tracing::warn!(
            result = status.frame_gen_result,
            "XeSS frame generation: generating failed; paused for this frame"
        );
        set_enabled(api, r, false);
        return;
    }
    SHOWN_EACH.store(status.frames_presented, Relaxed);
    if status.frames_presented > 1 {
        crate::overlay::perf::presented_besides(status.frames_presented - 1);
        if GENERATED.fetch_add(u64::from(status.frames_presented - 1), Relaxed) == 0 {
            tracing::info!(
                shown = status.frames_presented,
                "XeSS frame generation: generating"
            );
        }
    }
}

/// The HUD-less picture at the back buffer's size, for a frame whose first plane is drawn scaled into a larger
/// picture (the title's world at the render size it was given under an interface plane at its display size): XeSS FG
/// refuses a HUD-less picture of another size than the back buffer ("hudless and backbuffer resource resolutions must
/// match"). The present copies the back buffer into it after the first plane and before the others; at rest it is a
/// shader resource ([`HUDLESS_REST`]). One for every frame: the queue runs their copies and XeSS FG's reads in order.
static HUDLESS: Mutex<Option<(ID3D12Resource, u64, u32, i32)>> = Mutex::new(None);

/// The state [`hudless_like`]'s texture rests in between presents.
pub(crate) const HUDLESS_REST: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATES(0x40 | 0x80);

/// A texture like the back buffer `back` (its size and format, no other use), made once per size and format.
pub(crate) fn hudless_like(back: &ID3D12Resource) -> Option<ID3D12Resource> {
    use windows::Win32::Graphics::Direct3D12::D3D12_RESOURCE_FLAG_NONE;
    // SAFETY: a live resource.
    let mut desc = unsafe { back.GetDesc() };
    let mut slot = HUDLESS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((texture, ..)) = slot
        .as_ref()
        .filter(|(_, w, h, f)| (*w, *h, *f) == (desc.Width, desc.Height, desc.Format.0))
    {
        return Some(texture.clone());
    }
    desc.Flags = D3D12_RESOURCE_FLAG_NONE;
    desc.Alignment = 0;
    let made = crate::dlssfg::texture(&desc, HUDLESS_REST)?;
    tracing::info!(
        width = desc.Width,
        height = desc.Height,
        format = desc.Format.0,
        "XeSS frame generation: HUD-less picture made at the back buffer's size"
    );
    *slot = Some((made.clone(), desc.Width, desc.Height, desc.Format.0));
    Some(made)
}
