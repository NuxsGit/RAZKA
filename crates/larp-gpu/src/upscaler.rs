//! AMD FidelityFX Super Resolution in place of the title's console FidelityFX
//! upscaler (`LARP_UPSCALER=off` leaves the title's TAAU untouched).
//!
//! The title imports four functions from `amd_fidelityfx_loader_xbox.dll`.
//! [`create_context`], [`destroy_context`], [`query`] and [`dispatch`] forward
//! those calls to the host FidelityFX runtime ([`crate::fsr`]), translating
//! console resources and command lists to their D3D12 counterparts.
//!
//! A selection change is applied at the title's own frame reset, on its render
//! thread, so every render target and the FSR context are rebuilt together.

use std::ffi::c_void;
#[cfg(feature = "diagnostics")]
use std::sync::Mutex;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::ID3D12Resource;

use crate::console::Console;
use crate::object::This;

pub fn wanted() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var("LARP_UPSCALER").map_or(true, |v| !v.trim().eq_ignore_ascii_case("off"))
    })
}

/// The title's TAAU, automatic backend selection, and AMD FSR. Numeric values
/// stay compatible with existing settings files: the retired vendor value `1`
/// now means the safe automatic choice and never loads a vendor runtime.
pub const OWN: u32 = 0;
pub const AUTO: u32 = 1;
pub const FSR: u32 = 2;
const DEFAULT: u32 = u32::MAX;

static ASKED_UPSCALER: AtomicU32 = AtomicU32::new(DEFAULT);
static ASKED_SCALE: AtomicU32 = AtomicU32::new(0x3F00_0000);
static TAKEN: AtomicU64 = AtomicU64::new(NOT_TAKEN);
const NOT_TAKEN: u64 = u64::MAX;
const UPSCALER_SHIFT: u32 = 32;
static MISSING: OnceLock<String> = OnceLock::new();
static RESET_REQUEST: AtomicU32 = AtomicU32::new(0);
static RENDER_THREAD: AtomicBool = AtomicBool::new(false);
static NOT_USED: OnceLock<String> = OnceLock::new();
const GRID: i32 = 16;

// A title pointer does not fit in AtomicU32 on 64-bit hosts.
static RESET_ADDRESS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn ready(upscaler: u32) -> bool {
    match upscaler {
        FSR => crate::fsr::ready(),
        _ => true,
    }
}

fn name(upscaler: u32) -> &'static str {
    match upscaler {
        FSR => "FSR",
        _ => "the title's TAAU",
    }
}

fn upscaler_of(taken: u64) -> u32 {
    (taken >> UPSCALER_SHIFT) as u32
}

fn asked_upscaler() -> u32 {
    match ASKED_UPSCALER.load(Relaxed) {
        DEFAULT | AUTO => {
            if ready(FSR) {
                FSR
            } else {
                OWN
            }
        }
        FSR if ready(FSR) => FSR,
        _ => OWN,
    }
}

static BUDGETED_OUTPUT: OnceLock<(u32, u32)> = OnceLock::new();

pub fn render_pools_ready(width: u32, height: u32) {
    if BUDGETED_OUTPUT.set((width, height)).is_ok()
        && TAKEN.load(Relaxed) == NOT_TAKEN
        && SIZES.load(Relaxed) == 0
        && RESET_ADDRESS.load(Relaxed) != 0
        && let Some(scale) = fsr_mip_scale(selection(), None)
    {
        crate::mip_bias::set_scale(Some(scale));
    }
}

/// Series S keeps its memory-safe Quality ceiling for custom native requests.
fn native_allowed(console: Console, _upscaler: u32, _output: Option<(u32, u32)>) -> bool {
    console == Console::SeriesX
}

pub fn native_available() -> bool {
    let backend = if NOT_USED.get().is_some() {
        OWN
    } else {
        asked_upscaler()
    };
    native_allowed(
        crate::console::current(),
        backend,
        BUDGETED_OUTPUT.get().copied(),
    )
}

const NATIVE: f32 = 0.98;
const QUALITY: f32 = 2.0 / 3.0;

fn resolved_scale(scale: f32, console: Console, upscaler: u32, output: Option<(u32, u32)>) -> f32 {
    if console == Console::SeriesS
        && scale >= NATIVE
        && (scale != 1.0 || !native_allowed(console, upscaler, output))
    {
        return QUALITY;
    }
    scale
}

fn asked_for() -> u64 {
    let upscaler = asked_upscaler();
    let scale = f32::from_bits(ASKED_SCALE.load(Relaxed));
    let scale = resolved_scale(
        scale,
        crate::console::current(),
        upscaler,
        BUDGETED_OUTPUT.get().copied(),
    );
    u64::from(scale.to_bits()) | u64::from(upscaler) << UPSCALER_SHIFT
}

fn native_fallback(taken: u64) -> bool {
    crate::console::current() == Console::SeriesS
        && upscaler_of(taken) != OWN
        && f32::from_bits(ASKED_SCALE.load(Relaxed)) >= NATIVE
        && f32::from_bits(taken as u32) == QUALITY
}

pub fn ask_upscaler(which: Option<u32>) {
    let which = which
        .filter(|w| matches!(*w, OWN | AUTO | FSR))
        .unwrap_or(DEFAULT);
    ASKED_UPSCALER.store(which, Relaxed);
}

pub fn missing(upscaler: u32, why: &str) {
    if upscaler == FSR {
        let _ = MISSING.set(why.to_owned());
    }
}

pub fn ask_scale(scale: f64) {
    ASKED_SCALE.store((scale as f32).to_bits(), Relaxed);
}

pub fn reset_hooked(request: usize) {
    RESET_ADDRESS.store(request, Relaxed);
    RESET_REQUEST.store(u32::from(request != 0), Relaxed);
}

pub fn render_thread_hooked() {
    RENDER_THREAD.store(true, Relaxed);
}

pub fn not_used(why: &str) {
    let _ = NOT_USED.set(why.to_owned());
}

pub fn live() -> bool {
    NOT_USED.get().is_none() && RESET_ADDRESS.load(Relaxed) != 0 && RENDER_THREAD.load(Relaxed)
}

pub fn status() -> String {
    if let Some(why) = NOT_USED.get() {
        return format!("Not there: {why}.");
    }
    let mut said = Vec::new();
    if ASKED_UPSCALER.load(Relaxed) == FSR && !ready(FSR) {
        let why = MISSING.get().map_or("not readied", String::as_str);
        said.push(format!("FSR not there: {why}."));
    }
    match TAKEN.load(Relaxed) {
        taken if taken != NOT_TAKEN && taken != asked_for() => said.push(
            if live() {
                "Waits for the title's frame reset."
            } else {
                "Taken at the next start."
            }
            .to_owned(),
        ),
        taken if taken != NOT_TAKEN && native_fallback(taken) => {
            said.push("Series S native mode unavailable. Using Quality.".to_owned());
        }
        taken => {
            let selected = if taken == NOT_TAKEN {
                asked_for()
            } else {
                taken
            };
            if upscaler_of(selected) == FSR {
                said.push(
                    crate::fsr::version()
                        .map_or("FSR answers.".to_owned(), |v| format!("FSR {v} answers.")),
                );
            }
        }
    }
    said.join(" ")
}

fn taken() -> u64 {
    let asked = asked_for();
    match TAKEN.compare_exchange(NOT_TAKEN, asked, Relaxed, Relaxed) {
        Ok(_) => asked,
        Err(taken) => taken,
    }
}

pub fn render_frame_begins() {
    let request = RESET_ADDRESS.load(Relaxed);
    let taken = TAKEN.load(Relaxed);
    if request != 0 && taken != NOT_TAKEN && taken != asked_for() {
        // SAFETY: hooked byte in the title's mapped image, written on its render thread.
        unsafe { (request as *mut u8).write_volatile(1) };
    }
}

pub(crate) fn upscaler() -> u32 {
    upscaler_of(selection())
}

fn selection() -> u64 {
    match TAKEN.load(Relaxed) {
        NOT_TAKEN => asked_for(),
        taken => taken,
    }
}

pub(crate) fn on() -> bool {
    upscaler() == FSR
}

fn fsr_mip_scale(selected: u64, measured: Option<f32>) -> Option<f32> {
    (upscaler_of(selected) == FSR)
        .then(|| measured.unwrap_or_else(|| f32::from_bits(selected as u32)))
        .filter(|ratio| ratio.is_finite() && *ratio > 0.0)
}

pub fn resetting() {
    SIZES.store(0, Relaxed);
    crate::slotfree::frame_reset();
    let asked = asked_for();
    let active = wanted() && NOT_USED.get().is_none() && upscaler_of(asked) == FSR;
    crate::mip_bias::set_scale(active.then(|| f32::from_bits(asked as u32)));
    let was = TAKEN.swap(asked, Relaxed);
    if was != asked {
        tracing::info!(
            upscaler = name(upscaler_of(asked)),
            scale = f32::from_bits(asked as u32),
            "upscaler: the settings' choice taken at the title's frame reset"
        );
    }
}

pub fn answers() -> bool {
    wanted() && NOT_USED.get().is_none() && upscaler_of(taken()) == FSR
}

pub fn render_size(width: i32, height: i32) -> (i32, i32) {
    let selected = taken();
    let mut scale = f32::from_bits(selected as u32);
    let mismatch = scale == 1.0
        && crate::console::current() == Console::SeriesS
        && BUDGETED_OUTPUT.get().copied() != Some((width as u32, height as u32));
    if mismatch {
        scale = QUALITY;
    }
    if mismatch || native_fallback(selected) {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Relaxed) {
            tracing::warn!(
                width,
                height,
                "Series S native mode unavailable. Using Quality."
            );
        }
    }
    let render = scaled_size(width, height, scale);
    if width > 0
        && render.0 > 0
        && NOT_USED.get().is_none()
        && let Some(scale) = fsr_mip_scale(selected, Some(render.0 as f32 / width as f32))
    {
        crate::mip_bias::set_scale(Some(scale));
    }
    render
}

fn scaled_size(width: i32, height: i32, scale: f32) -> (i32, i32) {
    // Exact native FSR / Native AA must preserve 1080-line outputs; only
    // downscaled render targets need complete 16x16 title tiles.
    let unit = if scale == 1.0 { 1 } else { GRID };
    let side = |output: i32| {
        let lines = (f64::from(output) * f64::from(scale) / f64::from(unit)).round() as i32;
        lines.min(output / unit).max(1) * unit
    };
    (side(width), side(height))
}

const FFX_OK: u32 = crate::ffx::OK;
const FFX_ERROR: u32 = crate::ffx::ERROR;
const FFX_UNKNOWN_DESCTYPE: u32 = crate::ffx::UNKNOWN_DESCTYPE;
const FFX_PARAMETER: u32 = crate::ffx::PARAMETER;
const CREATE_UPSCALE: u64 = crate::ffx::CREATE_UPSCALE;
const DISPATCH_UPSCALE: u64 = crate::ffx::DISPATCH_UPSCALE;
const QUERY_PHASE_COUNT: u64 = crate::ffx::QUERY_UPSCALE_JITTER_PHASE_COUNT;
const QUERY_JITTER_OFFSET: u64 = crate::ffx::QUERY_UPSCALE_JITTER_OFFSET;
const QUERY_GPU_MEMORY: u64 = crate::ffx::QUERY_UPSCALE_GPU_MEMORY;
const FFX_HDR: u32 = 1 << 0;
const FFX_DEPTH_INVERTED: u32 = 1 << 3;
const FFX_AUTO_EXPOSURE: u32 = 1 << 5;

pub fn mode_picked(picked: u32, answered: u32) {
    static SAID: AtomicBool = AtomicBool::new(false);
    if picked != answered && !SAID.swap(true, Relaxed) {
        tracing::debug!(picked, answered, "upscaler: title mode routed to host FSR");
    }
    FORCED.fetch_add(u64::from(picked != answered), Relaxed);
}

struct Context {
    flags: u32,
    max_render: [u32; 2],
    max_upscale: [u32; 2],
    fsr: crate::fsr::Context,
}

static FORCED: AtomicU64 = AtomicU64::new(0);
static QUERIES: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
static SIZES: AtomicU64 = AtomicU64::new(0);

fn pack_sizes(sizes: [u32; 4]) -> u64 {
    if sizes
        .iter()
        .any(|&side| side == 0 || side > u16::MAX as u32)
    {
        return 0;
    }
    sizes
        .into_iter()
        .fold(0, |bits, side| (bits << 16) | u64::from(side))
}

fn unpack_sizes(bits: u64) -> [u32; 4] {
    [48, 32, 16, 0].map(|shift| ((bits >> shift) & 0xffff) as u32)
}

pub(crate) fn dispatch_sizes() -> Option<[u32; 4]> {
    let bits = SIZES.load(Relaxed);
    (bits != 0).then(|| unpack_sizes(bits))
}

#[cfg(feature = "diagnostics")]
static JITTER: Mutex<Option<[f32; 4]>> = Mutex::new(None);

fn header_type(desc: *const u8) -> u64 {
    // SAFETY: every FidelityFX description starts with its 64-bit type.
    unsafe { desc.cast::<u64>().read_unaligned() }
}

fn read<T: Copy>(desc: *const u8, offset: usize) -> T {
    // SAFETY: offsets are from the public ffx_upscale.h layout.
    unsafe { desc.add(offset).cast::<T>().read_unaligned() }
}

#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "system" fn create_context(
    context: *mut *mut c_void,
    desc: *const u8,
    _alloc: *const c_void,
) -> u32 {
    let _zone = larp_tracy::zone!("upscaler: create context");
    if context.is_null() || desc.is_null() {
        return FFX_PARAMETER;
    }
    if header_type(desc) != CREATE_UPSCALE {
        once_unknown("create", header_type(desc));
        return FFX_UNKNOWN_DESCTYPE;
    }
    if !answers() {
        // SAFETY: leave the title's output slot deterministic on refusal.
        unsafe { context.write(std::ptr::null_mut()) };
        return FFX_ERROR;
    }
    let (fsr, code) = crate::fsr::create(desc);
    let ctx = Context {
        flags: read(desc, 0x10),
        max_render: [read(desc, 0x14), read(desc, 0x18)],
        max_upscale: [read(desc, 0x1C), read(desc, 0x20)],
        fsr,
    };
    tracing::info!(
        flags = format_args!("{:#x}", ctx.flags),
        hdr = ctx.flags & FFX_HDR != 0,
        depth_inverted = ctx.flags & FFX_DEPTH_INVERTED != 0,
        auto_exposure = ctx.flags & FFX_AUTO_EXPOSURE != 0,
        max_render = format_args!("{}x{}", ctx.max_render[0], ctx.max_render[1]),
        max_upscale = format_args!("{}x{}", ctx.max_upscale[0], ctx.max_upscale[1]),
        "upscaler: the title made its host FSR context"
    );
    // SAFETY: the title owns this slot and destroys the context once.
    unsafe { context.write(Box::into_raw(Box::new(ctx)).cast()) };
    code
}

#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "system" fn destroy_context(context: *mut *mut c_void, _alloc: *const c_void) -> u32 {
    if context.is_null() {
        return FFX_PARAMETER;
    }
    // SAFETY: slot written by create_context.
    let ctx = unsafe { context.read() };
    if ctx.is_null() {
        return FFX_PARAMETER;
    }
    // SAFETY: unique Box created above, destroyed once by the title.
    drop(unsafe { Box::from_raw(ctx.cast::<Context>()) });
    // SAFETY: clear the title's slot.
    unsafe { context.write(std::ptr::null_mut()) };
    FFX_OK
}

fn halton(index: i32, base: i32) -> f32 {
    let (mut f, mut result) = (1.0f32, 0.0f32);
    let mut current = index;
    while current > 0 {
        f /= base as f32;
        result += f * (current % base) as f32;
        current = (current as f32 / base as f32).floor() as i32;
    }
    result
}

#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "system" fn query(context: *mut *mut c_void, desc: *mut u8) -> u32 {
    if desc.is_null() {
        return FFX_PARAMETER;
    }
    // SAFETY: context is nullable in the FidelityFX API.
    let ctx = if context.is_null() {
        std::ptr::null_mut()
    } else {
        unsafe { context.read() }
    };
    if !ctx.is_null() {
        // SAFETY: live Context until destroy_context.
        let ctx = unsafe { &*ctx.cast::<Context>() };
        if let Some(code) = crate::fsr::query(&ctx.fsr, desc) {
            let i = match header_type(desc) {
                QUERY_PHASE_COUNT => 0,
                QUERY_JITTER_OFFSET => 1,
                _ => 2,
            };
            QUERIES[i].fetch_add(1, Relaxed);
            return code;
        }
    }
    let desc = desc.cast_const();
    match header_type(desc) {
        QUERY_PHASE_COUNT => {
            QUERIES[0].fetch_add(1, Relaxed);
            let render: u32 = read(desc, 0x10);
            let display: u32 = read(desc, 0x14);
            let out: *mut i32 = read(desc, 0x18);
            if render == 0 || out.is_null() {
                return FFX_PARAMETER;
            }
            let count = (8.0f32 * (display as f32 / render as f32).powf(2.0)) as i32;
            // SAFETY: validated title out pointer.
            unsafe { out.write(count) };
            FFX_OK
        }
        QUERY_JITTER_OFFSET => {
            QUERIES[1].fetch_add(1, Relaxed);
            let index: i32 = read(desc, 0x10);
            let count: i32 = read(desc, 0x14);
            let (x, y): (*mut f32, *mut f32) = (read(desc, 0x18), read(desc, 0x20));
            if count <= 0 || x.is_null() || y.is_null() {
                return FFX_PARAMETER;
            }
            let i = index.rem_euclid(count) + 1;
            // SAFETY: validated title out pointers.
            unsafe {
                x.write(halton(i, 2) - 0.5);
                y.write(halton(i, 3) - 0.5);
            }
            FFX_OK
        }
        QUERY_GPU_MEMORY => {
            QUERIES[2].fetch_add(1, Relaxed);
            let out: *mut u64 = read(desc, 0x10);
            if out.is_null() {
                return FFX_PARAMETER;
            }
            // SAFETY: FfxApiEffectMemoryUsage is two u64 values.
            unsafe {
                out.write_unaligned(0);
                out.add(1).write_unaligned(0);
            }
            FFX_OK
        }
        other => {
            QUERIES[3].fetch_add(1, Relaxed);
            once_unknown("query", other);
            FFX_UNKNOWN_DESCTYPE
        }
    }
}

fn once_unknown(call: &str, kind: u64) {
    static SAID: AtomicBool = AtomicBool::new(false);
    if !SAID.swap(true, Relaxed) {
        tracing::warn!(
            call,
            kind = format_args!("{kind:#x}"),
            "upscaler: unknown FidelityFX description"
        );
    }
}

pub(crate) fn input_resource<'a>(
    list: &crate::host::HostList,
    resource: This,
) -> Option<&'a ID3D12Resource> {
    const NON_PIXEL_SHADER_RESOURCE: u32 = 0x40;
    if resource.is_null() {
        return None;
    }
    let aliased = crate::resource::alias_of(resource)
        .is_some_and(|source| crate::texture::alias(list, resource, source));
    #[cfg(feature = "diagnostics")]
    if !aliased
        && let Some(t) = crate::resource::host_resource(resource)
        && crate::texture::title_written(t)
    {
        crate::texture::used(resource);
    }
    #[cfg(not(feature = "diagnostics"))]
    let _ = aliased;
    crate::list::uses(list, resource, NON_PIXEL_SHADER_RESOURCE);
    crate::resource::host_resource(resource)
}

pub(crate) fn output_resource<'a>(
    list: &crate::host::HostList,
    resource: This,
) -> Option<&'a ID3D12Resource> {
    const UNORDERED_ACCESS: u32 = 0x8;
    if resource.is_null() {
        return None;
    }
    crate::list::uses(list, resource, UNORDERED_ACCESS);
    crate::resource::host_resource(resource)
}

#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub extern "system" fn dispatch(context: *mut *mut c_void, desc: *const u8) -> u32 {
    let _zone = larp_tracy::zone!("upscaler: dispatch");
    if context.is_null() || desc.is_null() {
        return FFX_PARAMETER;
    }
    if header_type(desc) != DISPATCH_UPSCALE {
        once_unknown("dispatch", header_type(desc));
        return FFX_UNKNOWN_DESCTYPE;
    }
    // SAFETY: slot created by create_context.
    let ctx = unsafe { context.read() };
    if ctx.is_null() {
        return FFX_PARAMETER;
    }
    // SAFETY: live until destroy_context.
    let ctx = unsafe { &*ctx.cast::<Context>() };
    let title_list = read::<usize>(desc, 0x10) as This;
    let render: [u32; 2] = [read(desc, 0x178), read(desc, 0x17C)];
    let upscale: [u32; 2] = [read(desc, 0x180), read(desc, 0x184)];
    SIZES.store(
        pack_sizes([render[0], render[1], upscale[0], upscale[1]]),
        Relaxed,
    );
    if upscale[0] > 0 && render[0] > 0 {
        crate::mip_bias::set_scale(Some(render[0] as f32 / upscale[0] as f32));
    }
    #[cfg(feature = "diagnostics")]
    {
        let jitter: [f32; 2] = [read(desc, 0x168), read(desc, 0x16C)];
        let mut j = JITTER.lock().unwrap_or_else(|e| e.into_inner());
        let j = j.get_or_insert([f32::MAX, f32::MIN, f32::MAX, f32::MIN]);
        *j = [
            j[0].min(jitter[0]),
            j[1].max(jitter[0]),
            j[2].min(jitter[1]),
            j[3].max(jitter[1]),
        ];
    }
    crate::fsr::dispatch(&ctx.fsr, ctx.flags, desc, title_list)
}

#[cfg(feature = "diagnostics")]
pub(crate) fn report(frames: f64) {
    if !crate::fsr::ready() {
        return;
    }
    let per = |v: &AtomicU64| v.swap(0, Relaxed) as f64 / frames;
    let jitter = JITTER.lock().unwrap_or_else(|e| e.into_inner()).take();
    let jitter = jitter.map_or("none".to_owned(), |j| {
        format!("x {:.3}..{:.3}, y {:.3}..{:.3}", j[0], j[1], j[2], j[3])
    });
    let s = unpack_sizes(SIZES.load(Relaxed));
    tracing::debug!(
        "  upscaler (LARP_UPSCALER): {}; queries {:.2} phase counts, {:.2} jitters, {:.2} memory, {:.2} other; jitter {jitter}; last render {}x{}, output {}x{}; {} mode picks routed to FidelityFX",
        crate::fsr::report(frames),
        per(&QUERIES[0]),
        per(&QUERIES[1]),
        per(&QUERIES[2]),
        per(&QUERIES[3]),
        s[0],
        s[1],
        s[2],
        s[3],
        FORCED.load(Relaxed),
    );
}

#[cfg(test)]
mod tests {
    use super::{Console, FSR, OWN, QUALITY, native_allowed, resolved_scale, scaled_size};

    #[test]
    fn native_fsr_preserves_exact_1080p_and_scaled_modes_use_whole_tiles() {
        assert_eq!(scaled_size(1920, 1080, 1.0), (1920, 1080));
        assert_eq!(scaled_size(2560, 1440, 1.0), (2560, 1440));
        for (scale, expected) in [
            (0.77, (1472, 832)),
            (QUALITY, (1280, 720)),
            (0.58, (1120, 624)),
            (0.5, (960, 544)),
            (1.0 / 3.0, (640, 368)),
        ] {
            assert_eq!(scaled_size(1920, 1080, scale), expected);
        }
        assert_eq!(scaled_size(3440, 1440, 0.58), (2000, 832));
    }

    #[test]
    fn series_x_allows_native_and_series_s_falls_back_to_quality() {
        assert!(native_allowed(Console::SeriesX, FSR, Some((1920, 1080))));
        assert!(!native_allowed(Console::SeriesS, FSR, Some((1920, 1080))));
        assert_eq!(resolved_scale(1.0, Console::SeriesX, FSR, None), 1.0);
        assert_eq!(
            resolved_scale(1.0, Console::SeriesS, FSR, Some((1920, 1080))),
            QUALITY
        );
        assert_eq!(resolved_scale(1.0, Console::SeriesS, OWN, None), QUALITY);
    }

    #[test]
    fn overlay_reads_one_complete_dispatch() {
        let sizes = [1707, 960, 2560, 1440];
        assert_eq!(super::unpack_sizes(super::pack_sizes(sizes)), sizes);
        assert_eq!(super::pack_sizes([1920, 0, 1920, 1080]), 0);
        assert_eq!(super::pack_sizes([65536, 720, 1920, 1080]), 0);
    }

    #[test]
    fn retired_backend_ids_never_select_a_foreign_runtime() {
        assert_eq!(super::AUTO, 1);
        assert_eq!(super::FSR, 2);
        super::ask_upscaler(Some(3));
        assert!(matches!(super::asked_upscaler(), OWN | FSR));
    }
}
