//! AMD FSR in place of the title's FidelityFX upscaler: the second answer
//! of [`crate::dlss`], whose four entry points pass a context made for FSR
//! here. The title's descriptions are FidelityFX's public API, the same
//! structures AMD's PC runtime takes ([`crate::ffx`]), so FSR is the title's
//! own calls passed on with what names the console replaced by the host's:
//! the backend description, the command list and the resources.
//!
//! The runtime picks the newest upscaler the card has (FSR 4 on the AMD
//! cards that have it, else FSR 3.1); [`version`] says which.
//!
//! AMD's documents ask that every input be readable by a compute shader
//! when the dispatch is recorded, and the output writable
//! (`super-resolution-upscaler.md`, "Input resources"). A title texture's
//! host texture is driven by enhanced barriers alone (`crate::barriers`),
//! and is in the layout the title's barriers leave it in: the state the
//! title states in the description. So each resource is stated as the
//! title states it where that holds the read or unordered access the
//! runtime needs; one stated without (the title's reactive and
//! transparency masks, left as its mask pass wrote them,
//! `gctx_ffx_dispatch_pass_q`) is moved for the
//! dispatch and back by a transition of the title's kind
//! ([`crate::barriers::title_transition`]). Not known, the SDK having no
//! backend source: whether the runtime records barriers of its own on what
//! it is handed.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

use windows::core::Interface;

use crate::ffx::{self, Header};
use crate::object::This;

/// `ffxCreateContextDescUpscale`.
#[repr(C)]
#[derive(Clone, Copy)]
struct CreateUpscale {
    header: Header,
    flags: u32,
    max_render: [u32; 2],
    max_upscale: [u32; 2],
    message: Option<Message>,
}

/// `ffxCreateContextDescUpscaleVersion`: the version of the headers the
/// descriptions' layout is from.
#[repr(C)]
struct UpscaleVersion {
    header: Header,
    version: u32,
}

/// `ffxApiMessage`.
type Message = unsafe extern "C" fn(kind: u32, text: *const u16);

/// `ffxDispatchDescUpscale` (its booleans as bytes, as the title writes
/// them).
#[repr(C)]
#[derive(Clone, Copy)]
struct DispatchUpscale {
    header: Header,
    command_list: *mut c_void,
    /// Colour, depth, motion vectors, exposure, reactive, transparency and
    /// composition, output.
    resources: [ffx::Resource; 7],
    jitter: [f32; 2],
    vectors_scale: [f32; 2],
    render: [u32; 2],
    upscale: [u32; 2],
    sharpen: u8,
    sharpness: f32,
    frame_ms: f32,
    pre_exposure: f32,
    reset: u8,
    planes: [f32; 2],
    fov: f32,
    meters: f32,
    flags: u32,
}

const _: () = {
    assert!(std::mem::size_of::<ffx::Resource>() == 0x30);
    assert!(std::mem::size_of::<CreateUpscale>() == 0x30);
    assert!(std::mem::offset_of!(DispatchUpscale, jitter) == 0x168);
    assert!(std::mem::offset_of!(DispatchUpscale, sharpness) == 0x18C);
    assert!(std::mem::offset_of!(DispatchUpscale, reset) == 0x198);
    assert!(std::mem::size_of::<DispatchUpscale>() == 0x1B0);
};

const OUTPUT: usize = 6;
/// The inputs the dispatch cannot do without: colour, depth, motion
/// vectors.
const REQUIRED: [usize; 3] = [0, 1, 2];

/// `FFX_UPSCALE_ENABLE_*` create flags the frame generation is told.
const DISPLAY_RESOLUTION_MV: u32 = 1 << 1;
const MV_JITTERED: u32 = 1 << 2;
const DEPTH_INVERTED: u32 = 1 << 3;

/// FSR's optional automatic exposure adjustment.
const AUTO_EXPOSURE: u32 = 1 << 5;

static WITHOUT_AUTO_EXPOSURE: OnceLock<bool> = OnceLock::new();
static PRE_EXPOSURE: OnceLock<Option<f32>> = OnceLock::new();

fn parse_without_auto_exposure(value: Option<&str>) -> bool {
    value.is_some_and(|value| {
        matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "0" | "off" | "false" | "no"
        )
    })
}

fn without_auto_exposure() -> bool {
    *WITHOUT_AUTO_EXPOSURE.get_or_init(|| {
        parse_without_auto_exposure(larp_core::startup::read("fsr_auto_exposure").ok().as_deref())
    })
}

fn parse_pre_exposure(value: Option<&str>) -> Option<f32> {
    value?
        .trim()
        .parse::<f32>()
        .ok()
        .filter(|value| value.is_finite() && *value > 0.0)
}

fn pre_exposure_override() -> Option<f32> {
    *PRE_EXPOSURE
        .get_or_init(|| parse_pre_exposure(larp_core::startup::read("fsr_pre_exposure").ok().as_deref()))
}

fn safe_pre_exposure(title: f32, configured: Option<f32>) -> f32 {
    configured.unwrap_or_else(|| if title.is_finite() && title > 0.0 { title } else { 1.0 })
}

/// The runtime's answer, at the first ask.
static PREPARED: OnceLock<Result<String, String>> = OnceLock::new();

/// Makes the runtime ready ([`crate::ffx::prepare`]) and checks that it
/// offers an upscaler on the host device. Ok: the line to print; Err: why
/// FSR is not used.
pub fn prepare() -> Result<String, String> {
    PREPARED
        .get_or_init(|| {
            let line = ffx::prepare()?;
            if ffx::versions(ffx::CREATE_UPSCALE).is_empty() {
                return Err(format!("the FidelityFX runtime offers no upscaler on this device ({line})"));
            }
            Ok(line)
        })
        .clone()
}

/// FSR can answer: [`prepare`] found the runtime and an upscaler.
pub fn ready() -> bool {
    PREPARED.get().is_some_and(Result::is_ok)
}

/// The version the last context made runs, as the runtime names it.
static RUNNING: Mutex<Option<String>> = Mutex::new(None);

/// Which FSR upscaler implementation and major version the menu asks for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VersionChoice {
    #[default]
    Auto,
    Fsr3,
    Fsr4,
    Cyboman(ffx::CybomanVariant),
}

impl VersionChoice {
    pub(crate) const fn tag(self) -> u8 {
        match self {
            Self::Auto => 0,
            Self::Fsr3 => 1,
            Self::Fsr4 => 2,
            Self::Cyboman(ffx::CybomanVariant::Exact) => 3,
            Self::Cyboman(ffx::CybomanVariant::LiteExact) => 4,
        }
    }

    const fn from_tag(tag: u8) -> Self {
        match tag {
            1 => Self::Fsr3,
            2 => Self::Fsr4,
            3 => Self::Cyboman(ffx::CybomanVariant::Exact),
            4 => Self::Cyboman(ffx::CybomanVariant::LiteExact),
            _ => Self::Auto,
        }
    }
}

static ASKED_VERSION: AtomicU8 = AtomicU8::new(0);

/// Selects the FSR upscaler version (`Auto`, `Fsr3`, `Fsr4`, or a `Cyboman` variant).
/// Taken at the title's next frame reset.
pub fn ask_version(choice: VersionChoice) {
    ASKED_VERSION.store(choice.tag(), Relaxed);
}

pub(crate) fn asked_version() -> VersionChoice {
    VersionChoice::from_tag(ASKED_VERSION.load(Relaxed))
}

fn match_version<'a>(versions: &'a [(u64, String)], want: &str) -> Option<(u64, &'a str)> {
    if want.eq_ignore_ascii_case("cyboman") {
        return versions
            .iter()
            .find(|(_, name)| name.to_ascii_lowercase().contains("cyboman"))
            .or_else(|| versions.iter().find(|(_, name)| name == "4" || name.starts_with("4.")))
            .map(|(id, name)| (*id, name.as_str()));
    }
    let prefix = format!("{want}.");
    versions
        .iter()
        .find(|(_, name)| name == want || name.starts_with(&prefix))
        .map(|(id, name)| (*id, name.as_str()))
}

fn startup_version() -> Option<String> {
    larp_core::startup::read("fsr_version")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

fn parse_startup_cyboman(value: &str) -> Option<ffx::CybomanVariant> {
    match value.trim().to_ascii_lowercase().as_str() {
        "cyboman" | "cyboman_exact" => Some(ffx::CybomanVariant::Exact),
        "cyboman_lite_exact" => Some(ffx::CybomanVariant::LiteExact),
        _ => None,
    }
}

fn requested_cyboman(choice: VersionChoice, startup: Option<&str>) -> Option<ffx::CybomanVariant> {
    match choice {
        VersionChoice::Cyboman(variant) => Some(variant),
        VersionChoice::Auto => startup.and_then(parse_startup_cyboman),
        VersionChoice::Fsr3 | VersionChoice::Fsr4 => None,
    }
}

fn cyboman_target(variant: ffx::CybomanVariant) -> Option<(&'static ffx::Api, Option<(u64, String)>)> {
    let cyboman = ffx::cyboman_api(variant).ok()?;
    let offered = ffx::versions_with(cyboman, ffx::CREATE_UPSCALE);
    let (id, name) = match_version(&offered, "cyboman")?;
    Some((cyboman, Some((id, name.to_owned()))))
}

fn resolve_target(choice: VersionChoice) -> Option<(&'static ffx::Api, Option<(u64, String)>)> {
    let stock = ffx::api()?;
    let startup = (choice == VersionChoice::Auto).then(startup_version).flatten();
    if let Some(variant) = requested_cyboman(choice, startup.as_deref()) {
        return Some(cyboman_target(variant).unwrap_or((stock, None)));
    }
    if choice == VersionChoice::Auto && startup.is_none()
        && let Some(lite) = cyboman_target(ffx::CybomanVariant::LiteExact)
    {
        return Some(lite);
    }
    let want = match choice {
        VersionChoice::Fsr3 => Some("3"),
        VersionChoice::Fsr4 => Some("4"),
        VersionChoice::Auto => startup.as_deref(),
        VersionChoice::Cyboman(_) => unreachable!(),
    };
    let selected = want.and_then(|w| {
        let offered = ffx::versions_with(stock, ffx::CREATE_UPSCALE);
        match_version(&offered, w).map(|(id, name)| (id, name.to_owned()))
    });
    Some((stock, selected))
}

/// If a Cyboman FSR 4 variant is requested but unavailable on this run, returns the reason.
pub(crate) fn cyboman_status() -> Option<String> {
    let choice = asked_version();
    let startup = (choice == VersionChoice::Auto).then(startup_version).flatten();
    let variant = requested_cyboman(choice, startup.as_deref())?;
    match ffx::cyboman_api(variant) {
        Err(why) => Some(format!("{} ({why})", variant.label())),
        Ok(cyboman) => {
            let offered = ffx::versions_with(cyboman, ffx::CREATE_UPSCALE);
            match_version(&offered, "cyboman")
                .is_none()
                .then(|| format!("{} offers no FSR 4 version on this GPU", variant.label()))
        }
    }
}

/// The FSR version that answers: the one the last context made runs, else
/// the version the current selection will pick.
pub fn version() -> Option<String> {
    let running = RUNNING.lock().unwrap_or_else(|e| e.into_inner()).clone();
    running.or_else(|| {
        if !ready() {
            return None;
        }
        let (api, selected) = resolve_target(asked_version())?;
        selected
            .map(|(_, name)| name)
            .or_else(|| ffx::versions_with(api, ffx::CREATE_UPSCALE).into_iter().next().map(|v| v.1))
    })
}

/// The runtime's context. Destroyed when the last share goes: the title's
/// context's, and each host list's that recorded a dispatch of it
/// ([`crate::host::HostList::hold`]), let go once it has run: the runtime
/// releases its resources at once.
struct Runtime {
    /// Creation key for reuse across title frame resets.
    flags: u32,
    max_render: [u32; 2],
    max_upscale: [u32; 2],
    title_version: Option<u32>,
    api: &'static ffx::Api,
    selected_id: Option<u64>,
    /// Force `reset = 1` on the first dispatch after adopting from cache.
    reset_next: AtomicBool,
    /// One caller at a time (`crate::ffx::Api`).
    context: Mutex<ffx::Context>,
}

/// 1-slot reusable FidelityFX upscaler runtime cache across frame resets.
static CACHED_RUNTIME: Mutex<Option<Arc<Runtime>>> = Mutex::new(None);

/// Frees any cached FidelityFX upscaler runtime (e.g. when switching to DLSS).
pub(crate) fn clear_cache() {
    let old = CACHED_RUNTIME.lock().unwrap_or_else(|e| e.into_inner()).take();
    drop(old);
}

// SAFETY: the runtime's handle, used under its lock.
unsafe impl Send for Runtime {}
// SAFETY: as above.
unsafe impl Sync for Runtime {}

impl Drop for Runtime {
    fn drop(&mut self) {
        let context = self.context.get_mut().unwrap_or_else(|e| e.into_inner());
        // SAFETY: a context `self.api` made, used by nothing still to run.
        let result = unsafe { (self.api.destroy)(context, std::ptr::null()) };
        if result != ffx::OK {
            tracing::warn!(result, "FSR: a context could not be destroyed");
        }
        DESTROYED.fetch_add(1, Relaxed);
    }
}

/// The FSR side of a context the title made: the runtime's, if it made one.
pub(crate) struct Context {
    runtime: Option<Arc<Runtime>>,
}

impl Drop for Context {
    fn drop(&mut self) {
        if let Some(rt) = self.runtime.take() {
            rt.reset_next.store(true, Relaxed);
            let old = CACHED_RUNTIME.lock().unwrap_or_else(|e| e.into_inner()).replace(rt);
            drop(old);
        }
    }
}

/// Since the start: contexts made and destroyed, and refused.
static CREATED: AtomicU64 = AtomicU64::new(0);
static DESTROYED: AtomicU64 = AtomicU64::new(0);
static REFUSED: AtomicU64 = AtomicU64::new(0);
/// Since the last report: dispatches recorded, failed, and with nothing
/// recorded (no host list, resource or context).
static EVALUATED: AtomicU64 = AtomicU64::new(0);
static FAILED: AtomicU64 = AtomicU64::new(0);
static SKIPPED: AtomicU64 = AtomicU64::new(0);

/// The runtime's messages, the first 50.
unsafe extern "C" fn message(kind: u32, text: *const u16) {
    static SAID: AtomicU64 = AtomicU64::new(0);
    if text.is_null() || SAID.fetch_add(1, Relaxed) >= 50 {
        return;
    }
    let mut len = 0;
    // SAFETY: the runtime passes a terminated string, valid for the call.
    while unsafe { text.add(len).read() } != 0 {
        len += 1;
    }
    // SAFETY: `len` characters, read above.
    let text = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, len) });
    let kind = if kind == 0 { "error" } else { "warning" };
    tracing::warn!(kind, "FSR: the runtime says: {}", text.trim_end());
}

/// The version description in the chain of the title's creation, if it has
/// one.
fn title_version(desc: *const u8) -> Option<u32> {
    // SAFETY: the title's description, its header first.
    let mut next = unsafe { desc.cast::<Header>().read_unaligned() }.next;
    // (The title chains two: its console backend's and the version.)
    for _ in 0..8 {
        if next.is_null() {
            return None;
        }
        // SAFETY: a description of the title's chain.
        let header = unsafe { next.read_unaligned() };
        if header.kind == ffx::CREATE_UPSCALE_VERSION {
            // SAFETY: `ffxCreateContextDescUpscaleVersion`.
            return Some(unsafe { next.cast::<UpscaleVersion>().read_unaligned() }.version);
        }
        next = header.next;
    }
    None
}

/// The title's `ffxCreateContextDescUpscale` made on the PC runtime: its
/// flags and sizes, its version description, the host device's backend in
/// place of its console's, and a message callback of ours (the title gives
/// none). Returns the context and the runtime's result; a refused context
/// has no runtime, and its dispatches record nothing.
pub(crate) fn create(desc: *const u8) -> (Context, u32) {
    let _zone = larp_tracy::zone!("upscaler: FSR context");
    // SAFETY: the title's description of this type.
    let title = unsafe { desc.cast::<CreateUpscale>().read_unaligned() };
    let refused = |why: &str, result: u32| {
        REFUSED.fetch_add(1, Relaxed);
        tracing::error!(
            result,
            "FSR: the title's upscaler context was not made: {why}; its dispatches record nothing and the output keeps \
             what it had"
        );
        (Context { runtime: None }, if result == ffx::OK { ffx::ERROR } else { result })
    };
    let Some((api, selected)) = resolve_target(asked_version()) else {
        return refused("no FidelityFX runtime", ffx::ERROR);
    };
    let Some(mut backend) = ffx::backend() else { return refused("no host device", ffx::ERROR) };
    let version = title_version(desc);
    let selected_id = selected.as_ref().map(|(id, _)| *id);
    // Reuse a cached runtime when the title recreates an identical context on
    // frame reset; drop any mismatched cached runtime before creating a new
    // one to avoid 2x peak VRAM overlap.
    {
        let mut cache = CACHED_RUNTIME.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(rt) = cache.take() {
            if rt.flags == title.flags
                && rt.max_render == title.max_render
                && rt.max_upscale == title.max_upscale
                && rt.title_version == version
                && std::ptr::eq(rt.api, api)
                && rt.selected_id == selected_id
            {
                return (Context { runtime: Some(rt) }, ffx::OK);
            }
            drop(cache);
            drop(rt);
        }
    }
    let mut override_desc = selected.map(|(id, name)| {
        tracing::info!(
            choice = ?asked_version(),
            selected = %name,
            id = format_args!("{id:#x}"),
            "FSR: selecting upscaler version"
        );
        ffx::OverrideVersion {
            header: Header::new(ffx::OVERRIDE_VERSION),
            version_id: id,
        }
    });
    let next = override_desc.as_mut().map_or(std::ptr::null_mut(), |ov| &raw mut ov.header);
    let mut version_desc = version.map(|version| UpscaleVersion {
        header: Header { kind: ffx::CREATE_UPSCALE_VERSION, next },
        version,
    });
    backend.header.next = version_desc.as_mut().map_or(next, |desc| &raw mut desc.header);
    let mut create = CreateUpscale {
        header: Header { kind: ffx::CREATE_UPSCALE, next: &mut backend.header },
        flags: if without_auto_exposure() { title.flags & !AUTO_EXPOSURE } else { title.flags },
        max_render: title.max_render,
        max_upscale: title.max_upscale,
        message: Some(message as Message),
    };
    let mut context: ffx::Context = std::ptr::null_mut();
    // (What the context takes of the card is in no pool of the account:
    // the system's figures around its making say it.)
    let memory = |when| {
        if let Some(host) = crate::host::host() {
            host.log_video_memory(when);
        }
    };
    memory("right before the FSR context is made");
    // SAFETY: the runtime's call with a chain of our descriptions, alive
    // for the call.
    let result = unsafe { (api.create)(&mut context, &mut create.header, std::ptr::null()) };
    memory("right after the FSR context is made");
    if result != ffx::OK || context.is_null() {
        *RUNNING.lock().unwrap_or_else(|e| e.into_inner()) = None;
        return refused("the runtime refused it", result);
    }
    CREATED.fetch_add(1, Relaxed);
    let running = ffx::provider_with(api, &mut context);
    tracing::info!(
        flags = format_args!("{:#x}", create.flags),
        title_flags = format_args!("{:#x}", title.flags),
        auto_exposure = create.flags & AUTO_EXPOSURE != 0,
        pre_exposure = pre_exposure_override(),
        max_render = format_args!("{}x{}", title.max_render[0], title.max_render[1]),
        max_upscale = format_args!("{}x{}", title.max_upscale[0], title.max_upscale[1]),
        headers = version.map_or("none".to_owned(), |v| format!("{}.{}.{}", v >> 22, (v >> 12) & 0x3FF, v & 0xFFF)),
        runs = running.as_deref().unwrap_or("?"),
        "FSR: the title's upscaler context made"
    );
    *RUNNING.lock().unwrap_or_else(|e| e.into_inner()) = running;
    (
        Context {
            runtime: Some(Arc::new(Runtime {
                flags: title.flags,
                max_render: title.max_render,
                max_upscale: title.max_upscale,
                title_version: version,
                api,
                selected_id,
                reset_next: AtomicBool::new(false),
                context: Mutex::new(context),
            })),
        },
        ffx::OK,
    )
}

/// `ffxQuery` on an FSR context: the jitter phase count, jitter offset and
/// memory queries passed to the runtime on its context, with no chain (each
/// is a header, plain values and out pointers into the title's memory).
/// None: not passed (no runtime context, or another query), for
/// [`crate::dlss::query`] to answer.
pub(crate) fn query(ctx: &Context, desc: *mut u8) -> Option<u32> {
    let runtime = ctx.runtime.as_ref()?;
    // SAFETY: the title's description, its header first.
    let kind = unsafe { desc.cast::<Header>().read_unaligned() }.kind;
    let size = match kind {
        ffx::QUERY_UPSCALE_JITTER_PHASE_COUNT => 0x20,
        ffx::QUERY_UPSCALE_JITTER_OFFSET => 0x28,
        ffx::QUERY_UPSCALE_GPU_MEMORY => 0x18,
        _ => return None,
    };
    let mut copy = [0u64; 5];
    // SAFETY: the title's description of `size` bytes, into ours of 40.
    unsafe { std::ptr::copy_nonoverlapping(desc.cast_const(), copy.as_mut_ptr().cast::<u8>(), size) };
    copy[1] = 0;
    let mut context = runtime.context.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: `runtime.api`'s context and a description of the type it names.
    Some(unsafe { (runtime.api.query)(&mut *context, copy.as_mut_ptr().cast()) })
}

/// `FfxApiResourceState` bits as the legacy D3D12 states the runtime's
/// barriers give them (`ffxGetDX12StateFromResourceState`).
fn legacy_state(state: u32) -> u32 {
    const MAP: [(u32, u32); 9] = [
        (ffx::STATE_UNORDERED_ACCESS, 0x8),
        (ffx::STATE_COMPUTE_READ, 0x40),
        (1 << 3, 0x80),   // pixel read
        (1 << 4, 0x800),  // copy source
        (1 << 5, 0x400),  // copy destination
        (1 << 6, 0x200),  // indirect argument
        (1 << 8, 0x4),    // render target
        (1 << 9, 0x10),   // depth attachment
        (1 << 0, 0),      // common
    ];
    MAP.iter().filter(|(bit, _)| state & bit != 0).fold(0, |s, (_, legacy)| s | legacy)
}

fn once_failed(what: &str, result: u32) {
    FAILED.fetch_add(1, Relaxed);
    static SAID: AtomicBool = AtomicBool::new(false);
    if !SAID.swap(true, Relaxed) {
        tracing::error!(
            what,
            result,
            "FSR: a call failed; the title's upscaled picture is not written (said once; counted)"
        );
    }
}

/// `ffxDispatch` on an FSR context: the title's description recorded by the
/// runtime into the title's host list where the dispatch stands, with the
/// host list and host resources in place of the title's (each described as
/// the host texture is, the runtime's views being made of it), and the
/// layer's sharpening ([`crate::sharpen`]; the title asks none).
pub(crate) fn dispatch(ctx: &Context, ctx_flags: u32, desc: *const u8, title_list: This) -> u32 {
    let _zone = larp_tracy::zone!("upscaler: FSR dispatch");
    // SAFETY: the title's description of this type.
    let title = unsafe { desc.cast::<DispatchUpscale>().read_unaligned() };
    let Some(runtime) = ctx.runtime.clone() else {
        SKIPPED.fetch_add(1, Relaxed);
        return ffx::ERROR;
    };
    let mut code = ffx::ERROR;
    let mut ran = false;
    crate::list::with_state(title_list, |list, state| {
        ran = true;
        let named = title.resources.map(|r| r.resource as This);
        // Resolve host resources first so the alias copy is recorded before
        // the transition that synchronizes the input for the FSR dispatch.
        let host: Vec<_> = (0..7)
            .map(|i| match i {
                OUTPUT => crate::dlss::output_resource(list, named[i]),
                _ => crate::dlss::input_resource(list, named[i]),
            })
            .collect();
        // Each resource stated as the title states it, where that holds
        // the runtime's use; else moved for the dispatch (module comment).
        let needs = |i: usize| if i == OUTPUT { ffx::STATE_UNORDERED_ACCESS } else { ffx::STATE_COMPUTE_READ };
        let moved: Vec<(usize, u32, u32)> = (0..7)
            .filter(|&i| !named[i].is_null() && host[i].is_some() && crate::resource::host_side(named[i]).is_some())
            .filter(|&i| title.resources[i].state & needs(i) == 0)
            .map(|i| (i, legacy_state(title.resources[i].state), legacy_state(needs(i))))
            .collect();
        for &(i, from, to) in &moved {
            crate::barriers::title_transition(list, named[i] as usize, u32::MAX, from, to);
        }
        let missing: Vec<usize> = REQUIRED.into_iter().chain([OUTPUT]).filter(|&i| host[i].is_none()).collect();
        let mut result = None;
        if missing.is_empty() {
            let mut d = title;
            d.header.next = std::ptr::null_mut();
            d.command_list = list.list.as_raw();
            for (i, resource) in d.resources.iter_mut().enumerate() {
                let stated = if moved.iter().any(|m| m.0 == i) { needs(i) } else { title.resources[i].state };
                *resource = match host[i] {
                    Some(h) => ffx::resource(h, stated),
                    None => ffx::Resource::NONE,
                };
            }
            let sharpness = crate::sharpen::strength();
            d.sharpen = u8::from(sharpness > 0.0);
            d.sharpness = sharpness;
            d.pre_exposure = safe_pre_exposure(d.pre_exposure, pre_exposure_override());
            if runtime.reset_next.swap(false, Relaxed) {
                d.reset = 1;
            }
            let mut context = runtime.context.lock().unwrap_or_else(|e| e.into_inner());
            // SAFETY: the runtime's context, an open host list and live
            // host resources.
            crate::cardzones::own(list, "layer: FSR upscaling");
            result = Some(unsafe { (runtime.api.dispatch)(&mut *context, &d.header) });
            crate::cardzones::own(list, "the title's work behind its upscaler dispatch");
        } else {
            SKIPPED.fetch_add(1, Relaxed);
            static SAID: AtomicBool = AtomicBool::new(false);
            if !SAID.swap(true, Relaxed) {
                tracing::warn!(
                    missing = ?missing,
                    "FSR: a dispatch recorded nothing; a resource the title named (by its place: colour 0, depth 1, \
                     motion vectors 2, output 6) has no host copy, and the output keeps what it had (said once; counted)"
                );
            }
        }
        for &(i, from, to) in &moved {
            crate::barriers::title_transition(list, named[i] as usize, u32::MAX, to, from);
        }
        let Some(result) = result else { return };
        // The runtime left the list in a state of its own.
        state.after_foreign(list);
        // The list's run needs the context: destroyed only after it.
        list.hold(Box::new(runtime.clone()));
        if result != ffx::OK {
            once_failed("dispatching", result);
            return;
        }
        EVALUATED.fetch_add(1, Relaxed);
        code = ffx::OK;
        // The frame's depth, motion vectors and camera, for the frame
        // generated at its present.
        crate::dlssfg::dispatched(
            list,
            title_list,
            &crate::dlssfg::Dispatched {
                depth: named[1],
                vectors: named[2],
                render: title.render,
                upscale: title.upscale,
                vectors_scale: title.vectors_scale,
                jitter: title.jitter,
                reset: title.reset != 0,
                planes: title.planes,
                fov: title.fov,
                depth_inverted: ctx_flags & DEPTH_INVERTED != 0,
                vectors_jittered: ctx_flags & MV_JITTERED != 0,
                vectors_at_output: ctx_flags & DISPLAY_RESOLUTION_MV != 0,
            },
        );
    });
    if !ran {
        SKIPPED.fetch_add(1, Relaxed);
    }
    code
}

/// The FSR part of the upscaler's report line (diagnostics builds).
#[cfg(feature = "diagnostics")]
pub(crate) fn report(frames: f64) -> String {
    let per = |v: &AtomicU64| v.swap(0, Relaxed) as f64 / frames;
    format!(
        "FSR {:.2} dispatched, {:.2} failed, {:.2} with nothing recorded (no host list, resource or context); since \
         the start {} contexts made, {} destroyed, {} refused",
        per(&EVALUATED),
        per(&FAILED),
        per(&SKIPPED),
        CREATED.load(Relaxed),
        DESTROYED.load(Relaxed),
        REFUSED.load(Relaxed),
    )
}

#[cfg(test)]
mod tests {
    use super::{VersionChoice, match_version, parse_pre_exposure, parse_without_auto_exposure};

    #[test]
    fn version_choice_tags_round_trip() {
        for choice in [
            VersionChoice::Auto,
            VersionChoice::Fsr3,
            VersionChoice::Fsr4,
            VersionChoice::Cyboman(crate::ffx::CybomanVariant::Exact),
            VersionChoice::Cyboman(crate::ffx::CybomanVariant::LiteExact),
        ] {
            assert_eq!(VersionChoice::from_tag(choice.tag()), choice);
        }
    }

    #[test]
    fn match_version_selects_major_and_cyboman_providers() {
        let stock = vec![(0x401_0002, "4.1.2".to_owned()), (0x301_0006, "3.1.6".to_owned())];
        assert_eq!(match_version(&stock, "3"), Some((0x301_0006, "3.1.6")));
        assert_eq!(match_version(&stock, "4"), Some((0x401_0002, "4.1.2")));
        assert_eq!(match_version(&stock, "3.1.6"), Some((0x301_0006, "3.1.6")));
        assert_eq!(match_version(&stock, "5"), None);

        let cyboman = vec![
            (0x401_0002, "4.1.2-exact-r3-cyboman".to_owned()),
            (0x301_0005, "3.1.5".to_owned()),
        ];
        assert_eq!(match_version(&cyboman, "cyboman"), Some((0x401_0002, "4.1.2-exact-r3-cyboman")));

        let unnamed_cyboman = vec![(0x401_0001, "4.1.1".to_owned()), (0x301_0005, "3.1.5".to_owned())];
        assert_eq!(match_version(&unnamed_cyboman, "cyboman"), Some((0x401_0001, "4.1.1")));
    }

    #[test]
    fn auto_exposure_override_only_disables_explicitly() {
        assert!(!parse_without_auto_exposure(None));
        assert!(!parse_without_auto_exposure(Some("1")));
        assert!(!parse_without_auto_exposure(Some("on")));
        assert!(!parse_without_auto_exposure(Some(" true ")));
        assert!(parse_without_auto_exposure(Some("0")));
        assert!(parse_without_auto_exposure(Some(" off ")));
        assert!(parse_without_auto_exposure(Some("FALSE")));
        assert!(parse_without_auto_exposure(Some("no")));
    }

    #[test]
    fn pre_exposure_override_accepts_only_positive_finite_floats() {
        assert_eq!(parse_pre_exposure(None), None);
        assert_eq!(parse_pre_exposure(Some("0.25")), Some(0.25));
        assert_eq!(parse_pre_exposure(Some(" 1.0 ")), Some(1.0));
        assert_eq!(parse_pre_exposure(Some("0")), None);
        assert_eq!(parse_pre_exposure(Some("-0.25")), None);
        assert_eq!(parse_pre_exposure(Some("NaN")), None);
        assert_eq!(parse_pre_exposure(Some("inf")), None);
        assert_eq!(parse_pre_exposure(Some("invalid")), None);
    }
}
