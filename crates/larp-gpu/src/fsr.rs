//! AMD FSR in place of the title's FidelityFX upscaler: the second answer
//! of [`crate::upscaler`], whose four entry points pass a context made for FSR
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
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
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

/// `ffxOverrideVersion`: selects one provider id returned by
/// `ffxQueryDescGetVersions` instead of letting the loader pick implicitly.
#[repr(C)]
struct OverrideVersion {
    header: Header,
    version_id: u64,
}

const _: () = {
    assert!(std::mem::size_of::<OverrideVersion>() == 0x18);
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum VersionRequest {
    Auto,
    Fsr31,
    Fsr4,
    Fsr41,
}

fn requested_version() -> VersionRequest {
    match std::env::var("LARP_FSR_VERSION")
        .ok()
        .as_deref()
        .map(str::trim)
    {
        Some("3.1") => VersionRequest::Fsr31,
        Some("4") => VersionRequest::Fsr4,
        Some("4.1") => VersionRequest::Fsr41,
        _ => VersionRequest::Auto,
    }
}

/// Provider names are SDK semantic versions (`3.1.4`, `4.0.2`), with some
/// driver providers prefixing a marketing name (`FSR 4.0.2`).
fn version_token(name: &str) -> &str {
    name.split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .find(|part| part.as_bytes().first().is_some_and(u8::is_ascii_digit))
        .unwrap_or("")
        .trim_matches('.')
}

fn provider_matches(name: &str, request: VersionRequest) -> bool {
    let token = version_token(name);
    match request {
        VersionRequest::Auto => true,
        VersionRequest::Fsr31 => token == "3.1" || token.starts_with("3.1."),
        VersionRequest::Fsr4 => token == "4" || token.starts_with("4."),
        VersionRequest::Fsr41 => token == "4.1" || token.starts_with("4.1."),
    }
}

/// Auto keeps FidelityFX's device-aware newest provider (FSR 4 on RDNA 4,
/// FSR 3.1 on RDNA 3). An explicit FSR 4 request safely falls back to 3.1;
/// an explicit 3.1 request never silently turns into FSR 4.
fn select_provider(
    versions: &[(u64, String)],
    request: VersionRequest,
    rdna4: bool,
) -> Option<(u64, String)> {
    let find = |wanted| {
        versions
            .iter()
            .find(|(_, name)| provider_matches(name, wanted))
            .cloned()
    };
    let rdna4_provider = || {
        find(VersionRequest::Fsr41).or_else(|| find(VersionRequest::Fsr4))
    };
    match request {
        VersionRequest::Auto if rdna4 => {
            rdna4_provider().or_else(|| find(VersionRequest::Fsr31))
        }
        VersionRequest::Auto | VersionRequest::Fsr31 => find(VersionRequest::Fsr31),
        // FSR 4's WMMA / FP8 path is RDNA 4-only, even if an external driver
        // provider happens to enumerate a 4.x id on another adapter. Prefer
        // the 4.1 ML provider whenever the runtime offers it.
        VersionRequest::Fsr4 if rdna4 => {
            rdna4_provider().or_else(|| find(VersionRequest::Fsr31))
        }
        VersionRequest::Fsr4 => find(VersionRequest::Fsr31),
        // An explicit 4.1 request means precisely that version; safely return
        // to the broadly supported 3.1 provider if 4.1 is absent.
        VersionRequest::Fsr41 if rdna4 => {
            find(VersionRequest::Fsr41).or_else(|| find(VersionRequest::Fsr31))
        }
        VersionRequest::Fsr41 => find(VersionRequest::Fsr31),
    }
}

fn device_provider(versions: &[(u64, String)], request: VersionRequest) -> Option<(u64, String)> {
    select_provider(versions, request, larp_shader::emit::host_is_rdna4())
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

/// The runtime's answer, at the first ask.
static PREPARED: OnceLock<Result<String, String>> = OnceLock::new();

/// Makes the runtime ready ([`crate::ffx::prepare`]) and checks that it
/// offers an upscaler on the host device. Ok: the line to print; Err: why
/// FSR is not used.
pub fn prepare() -> Result<String, String> {
    PREPARED
        .get_or_init(|| {
            let line = ffx::prepare()?;
            let versions = ffx::versions(ffx::CREATE_UPSCALE);
            if versions.is_empty() {
                return Err(format!(
                    "the FidelityFX runtime offers no upscaler on this device ({line})"
                ));
            }
            let request = requested_version();
            let selected = device_provider(&versions, request);
            if selected.is_none() {
                return Err(format!(
                    "the FidelityFX runtime does not offer requested FSR 3.1 ({line})"
                ));
            }
            if matches!(request, VersionRequest::Fsr4 | VersionRequest::Fsr41)
                && selected
                    .as_ref()
                    .is_some_and(|(_, name)| provider_matches(name, VersionRequest::Fsr31))
            {
                tracing::warn!(
                    "requested FSR 4.x provider is unavailable on this device or runtime; falling back to FSR 3.1"
                );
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

/// The FSR version that answers: the one the last context made runs, else
/// the newest the runtime offers (the one it picks).
pub fn version() -> Option<String> {
    let running = RUNNING.lock().unwrap_or_else(|e| e.into_inner()).clone();
    running.or_else(|| {
        if ready() {
            device_provider(&ffx::versions(ffx::CREATE_UPSCALE), requested_version()).map(|v| v.1)
        } else {
            None
        }
    })
}

/// The runtime's context. Destroyed when the last share goes: the title's
/// context's, and each host list's that recorded a dispatch of it
/// ([`crate::host::HostList::hold`]), let go once it has run: the runtime
/// releases its resources at once.
struct Runtime {
    /// One caller at a time (`crate::ffx::Api`).
    context: Mutex<ffx::Context>,
}

// SAFETY: the runtime's handle, used under its lock.
unsafe impl Send for Runtime {}
// SAFETY: as above.
unsafe impl Sync for Runtime {}

impl Drop for Runtime {
    fn drop(&mut self) {
        let Some(api) = ffx::api() else { return };
        let context = self.context.get_mut().unwrap_or_else(|e| e.into_inner());
        // SAFETY: a context the runtime made, used by nothing still to run.
        let result = unsafe { (api.destroy)(context, std::ptr::null()) };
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
        (
            Context { runtime: None },
            if result == ffx::OK {
                ffx::ERROR
            } else {
                result
            },
        )
    };
    let Some(api) = ffx::api() else {
        return refused("no FidelityFX runtime", ffx::ERROR);
    };
    if ffx::device_removed() {
        return refused("the host device is removed", ffx::ERROR);
    }
    let Some(mut backend) = ffx::backend() else {
        return refused("no host device", ffx::ERROR);
    };
    let request = requested_version();
    let selected = device_provider(&ffx::versions(ffx::CREATE_UPSCALE), request);
    if request != VersionRequest::Auto && selected.is_none() {
        return refused(
            "the requested FSR 3.1 provider is not installed",
            ffx::ERROR,
        );
    }
    let mut override_desc = OverrideVersion {
        header: Header::new(ffx::OVERRIDE_VERSION),
        version_id: selected.as_ref().map_or(0, |provider| provider.0),
    };
    let override_provider = request != VersionRequest::Auto && selected.is_some();
    let version = title_version(desc);
    // Build the chain tail first: `version_desc` must be complete before its
    // address is linked into `backend`, never patched behind a raw pointer.
    let mut version_desc = UpscaleVersion {
        header: Header {
            kind: ffx::CREATE_UPSCALE_VERSION,
            next: if override_provider {
                &mut override_desc.header
            } else {
                std::ptr::null_mut()
            },
        },
        version: version.unwrap_or(0),
    };
    if version.is_some() {
        backend.header.next = &mut version_desc.header;
    } else if override_provider {
        backend.header.next = &mut override_desc.header;
    }
    let mut create = CreateUpscale {
        header: Header {
            kind: ffx::CREATE_UPSCALE,
            next: &mut backend.header,
        },
        flags: title.flags,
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
        return refused("the runtime refused it", result);
    }
    CREATED.fetch_add(1, Relaxed);
    let running = ffx::provider(&mut context);
    tracing::info!(
        flags = format_args!("{:#x}", title.flags),
        max_render = format_args!("{}x{}", title.max_render[0], title.max_render[1]),
        max_upscale = format_args!("{}x{}", title.max_upscale[0], title.max_upscale[1]),
        headers = version.map_or("none".to_owned(), |v| format!(
            "{}.{}.{}",
            v >> 22,
            (v >> 12) & 0x3FF,
            v & 0xFFF
        )),
        runs = running.as_deref().unwrap_or("?"),
        requested = ?request,
        "FSR: the title's upscaler context made"
    );
    *RUNNING.lock().unwrap_or_else(|e| e.into_inner()) = running;
    (
        Context {
            runtime: Some(Arc::new(Runtime {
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
/// [`crate::upscaler::query`] to answer.
pub(crate) fn query(ctx: &Context, desc: *mut u8) -> Option<u32> {
    let runtime = ctx.runtime.as_ref()?;
    let api = ffx::api()?;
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
    unsafe {
        std::ptr::copy_nonoverlapping(desc.cast_const(), copy.as_mut_ptr().cast::<u8>(), size)
    };
    copy[1] = 0;
    let mut context = runtime.context.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: the runtime's context and a description of the type it names.
    Some(unsafe { (api.query)(&mut *context, copy.as_mut_ptr().cast()) })
}

/// `FfxApiResourceState` bits as the legacy D3D12 states the runtime's
/// barriers give them (`ffxGetDX12StateFromResourceState`).
fn legacy_state(state: u32) -> u32 {
    const MAP: [(u32, u32); 9] = [
        (ffx::STATE_UNORDERED_ACCESS, 0x8),
        (ffx::STATE_COMPUTE_READ, 0x40),
        (1 << 3, 0x80),  // pixel read
        (1 << 4, 0x800), // copy source
        (1 << 5, 0x400), // copy destination
        (1 << 6, 0x200), // indirect argument
        (1 << 8, 0x4),   // render target
        (1 << 9, 0x10),  // depth attachment
        (1 << 0, 0),     // common
    ];
    MAP.iter()
        .filter(|(bit, _)| state & bit != 0)
        .fold(0, |s, (_, legacy)| s | legacy)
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
    if ffx::device_removed() {
        SKIPPED.fetch_add(1, Relaxed);
        return ffx::ERROR;
    }
    let Some(api) = ffx::api() else {
        return ffx::ERROR;
    };
    let Some(runtime) = ctx.runtime.clone() else {
        SKIPPED.fetch_add(1, Relaxed);
        return ffx::ERROR;
    };
    let mut code = ffx::ERROR;
    let mut ran = false;
    crate::list::with_state(title_list, |list, state| {
        ran = true;
        let named = title.resources.map(|r| r.resource as This);
        // Each resource stated as the title states it, where that holds
        // the runtime's use; else moved for the dispatch (module comment).
        let needs = |i: usize| {
            if i == OUTPUT {
                ffx::STATE_UNORDERED_ACCESS
            } else {
                ffx::STATE_COMPUTE_READ
            }
        };
        let moved: Vec<(usize, u32, u32)> = (0..7)
            .filter(|&i| !named[i].is_null() && crate::resource::host_side(named[i]).is_some())
            .filter(|&i| title.resources[i].state & needs(i) == 0)
            .map(|i| {
                (
                    i,
                    legacy_state(title.resources[i].state),
                    legacy_state(needs(i)),
                )
            })
            .collect();
        for &(i, from, to) in &moved {
            crate::barriers::title_transition(list, named[i] as usize, u32::MAX, from, to);
        }
        let host: Vec<_> = (0..7)
            .map(|i| match i {
                OUTPUT => crate::upscaler::output_resource(list, named[i]),
                _ => crate::upscaler::input_resource(list, named[i]),
            })
            .collect();
        let missing: Vec<usize> = REQUIRED
            .into_iter()
            .chain([OUTPUT])
            .filter(|&i| host[i].is_none())
            .collect();
        let mut result = None;
        let mut cas_pass = None;
        if missing.is_empty() {
            let mut d = title;
            d.header.next = std::ptr::null_mut();
            d.command_list = list.list.as_raw();
            for (i, resource) in d.resources.iter_mut().enumerate() {
                let stated = if moved.iter().any(|m| m.0 == i) {
                    needs(i)
                } else {
                    title.resources[i].state
                };
                *resource = match host[i] {
                    Some(h) => ffx::resource(h, stated),
                    None => ffx::Resource::NONE,
                };
            }
            let sharpness = crate::sharpen::strength();
            let hdr = ctx_flags & 1 != 0; // FFX_UPSCALE_ENABLE_HIGH_DYNAMIC_RANGE
            let output = host[OUTPUT].expect("missing was checked").as_raw();
            if crate::sharpen::mode() == crate::sharpen::Mode::Cas {
                cas_pass = crate::sharpen::prepare_upscaled_target(output, hdr);
            }
            if sharpness > 0.0
                && crate::sharpen::mode() == crate::sharpen::Mode::Cas
                && cas_pass.is_none()
            {
                crate::sharpen::note_fsr_cas_fallback();
            }
            if let Some((src, _, _)) = &cas_pass {
                // FSR writes straight into the sharpening scratch UAV. Our
                // CAS pass below then writes the title output with no copy.
                list.keep(src);
                d.resources[OUTPUT] = ffx::resource(src, ffx::STATE_UNORDERED_ACCESS);
                d.sharpen = 0;
            } else {
                d.sharpen = u8::from(sharpness > 0.0);
            }
            d.sharpness = sharpness;
            let mut context = runtime.context.lock().unwrap_or_else(|e| e.into_inner());
            // SAFETY: the runtime's context, an open host list and live
            // host resources.
            result = Some(unsafe { (api.dispatch)(&mut *context, &d.header) });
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
        // When CAS will write the title output after FSR wrote our scratch,
        // keep that output in UAV layout until `record_from` has dispatched.
        let keep_output_uav = result == Some(ffx::OK) && cas_pass.is_some();
        for &(i, from, to) in &moved {
            if keep_output_uav && i == OUTPUT {
                continue;
            }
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
        if let Some((src, strength, mode)) = cas_pass {
            let output = host[OUTPUT].expect("missing was checked").as_raw();
            let hdr = ctx_flags & 1 != 0;
            if crate::sharpen::record_from(list, state, &src, output, hdr, strength, mode) {
                crate::sharpen::note_fsr_cas_recorded(hdr);
            } else {
                crate::sharpen::note_fsr_cas_copy_fallback();
            }
        }
        if keep_output_uav {
            for &(i, from, to) in &moved {
                if i == OUTPUT {
                    crate::barriers::title_transition(list, named[i] as usize, u32::MAX, to, from);
                }
            }
        }
        // The frame's depth, motion vectors and camera, for the frame
        // generated at its present.
        crate::framegen::dispatched(
            list,
            title_list,
            &crate::framegen::Dispatched {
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
    use super::*;

    fn versions() -> Vec<(u64, String)> {
        vec![
            (40, "4.0.2".into()),
            (31, "3.1.4".into()),
            (22, "2.2.1".into()),
        ]
    }

    fn versions_with_fsr41() -> Vec<(u64, String)> {
        vec![
            (40, "4.0.2".into()),
            (41, "FSR 4.1.0 ML".into()),
            (31, "3.1.4".into()),
        ]
    }

    #[test]
    fn provider_selection_honours_rdna_auto_explicit_and_fallback_modes() {
        assert_eq!(version_token("FSR 4.0.2"), "4.0.2");
        assert_eq!(
            select_provider(&versions(), VersionRequest::Auto, true)
                .unwrap()
                .0,
            40
        );
        assert_eq!(
            select_provider(&versions(), VersionRequest::Auto, false)
                .unwrap()
                .0,
            31
        );
        assert_eq!(
            select_provider(&versions(), VersionRequest::Fsr31, true)
                .unwrap()
                .0,
            31
        );
        assert_eq!(
            select_provider(&versions(), VersionRequest::Fsr4, true)
                .unwrap()
                .0,
            40
        );
        assert_eq!(
            select_provider(&versions_with_fsr41(), VersionRequest::Auto, true)
                .unwrap()
                .0,
            41,
            "RDNA 4 auto prefers the 4.1 ML provider over an earlier 4.0 entry"
        );
        assert_eq!(
            select_provider(&versions_with_fsr41(), VersionRequest::Fsr41, true)
                .unwrap()
                .0,
            41
        );
        // An externally enumerated 4.x provider is never selected off RDNA 4.
        assert_eq!(
            select_provider(&versions(), VersionRequest::Fsr4, false)
                .unwrap()
                .0,
            31
        );
        let rdna3 = versions()[1..].to_vec();
        assert_eq!(
            select_provider(&rdna3, VersionRequest::Fsr4, false)
                .unwrap()
                .0,
            31
        );
        assert_eq!(
            select_provider(&rdna3, VersionRequest::Auto, false)
                .unwrap()
                .0,
            31
        );
        assert!(select_provider(&versions()[2..], VersionRequest::Fsr31, true).is_none());
        assert!(select_provider(&versions()[2..], VersionRequest::Fsr4, true).is_none());
    }
}
