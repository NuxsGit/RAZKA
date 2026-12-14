//! Frame pacing: the title sets a frame interval and waits for each frame
//! to begin. Ours is a clock started by the first interval set, ticking
//! once per interval; the token is the frame number. Each event kind
//! (origin, vblank, flip) happens once per tick, so two waits for the same
//! kind never end on the same tick: the title polls the origin
//! with "token on time-out" (starting its next frame at once) and is paced
//! by a blocking wait for the flip before each present.
//!
//! shortcut: event offsets are ignored (every event is at the tick); tie
//! the clock to presentation if a title paces by them.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::object::{HRESULT, S_FALSE, S_OK, This};

/// What a wait returns when its time is up first.
const TIMEOUT: HRESULT = S_FALSE;
/// The frame-origin event: the one that starts frames and makes tokens.
const ORIGIN: u32 = 0;
/// Make the frame's token even if the wait times out (the title starts the
/// frame early).
const TOKEN_ON_TIMEOUT: u32 = 2;
const SIXTIETH: Duration = Duration::from_micros(16_667);
/// Final spin-wait margin before a frame-wait deadline (`1.5 ms`), absorbing
/// Windows `sleep()` timer overshoot (~0.5–1.5 ms) for smooth 30/40/60 FPS cap
/// frame pacing.
const SPIN_MARGIN: Duration = Duration::from_micros(1500);

/// Splits a wait duration into `(coarse_sleep, spin_tail)`: sleeps up to
/// [`SPIN_MARGIN`] before the deadline and spins the remaining tail.
fn sleep_spin_split(wait: Duration) -> (Duration, Duration) {
    if wait.is_zero() {
        return (Duration::ZERO, Duration::ZERO);
    }
    if wait > SPIN_MARGIN {
        (wait - SPIN_MARGIN, SPIN_MARGIN)
    } else {
        (Duration::ZERO, wait)
    }
}

/// Hybrid sleep + `SPIN_MARGIN` spin tail wait; returns immediately when
/// `wait` is zero.
fn sleep_then_spin(wait: Duration) {
    if wait.is_zero() {
        return;
    }
    let Some(deadline) = Instant::now().checked_add(wait) else {
        return;
    };
    let (coarse, _) = sleep_spin_split(wait);
    if !coarse.is_zero() {
        std::thread::sleep(coarse);
    }
    while Instant::now() < deadline {
        std::hint::spin_loop();
    }
}

struct Clock {
    start: Instant,
    interval: Duration,
    /// The tick number at `start` (ticks go on across interval changes).
    first: u64,
}

static CLOCK: Mutex<Option<Clock>> = Mutex::new(None);
static FRAME: AtomicU64 = AtomicU64::new(0);
/// Live `frame_rate` override from F10 (`larp_hle::settings::asking`, issue #219):
/// `(interval_us, until_frame)`. When the title commits a live `frame_rate` change,
/// its `frame_settings_apply_display_q` reads the previous value and calls
/// `SetFrameIntervalX` with the stale interval right before committing the new
/// block. Applying the new interval immediately and correcting any stale
/// `SetFrameIntervalX` during that commit window eliminates the 1-change lag.
static LIVE_OVERRIDE_US: AtomicU64 = AtomicU64::new(0);
static LIVE_OVERRIDE_UNTIL: AtomicU64 = AtomicU64::new(0);

/// Applies a live `frame_rate` cap from the layer's F10 settings menu immediately
/// and shields the clock against the title's stale `SetFrameIntervalX` calls
/// emitted during the same settings commit (#219).
pub fn apply_live_fps(fps: Option<u32>) {
    let Some(fps) = fps.filter(|&f| f > 0) else {
        LIVE_OVERRIDE_US.store(0, Ordering::Relaxed);
        LIVE_OVERRIDE_UNTIL.store(0, Ordering::Relaxed);
        return;
    };
    let us = (1_000_000u64 + u64::from(fps) / 2) / u64::from(fps);
    let until = FRAME.load(Ordering::Relaxed).saturating_add(4);
    LIVE_OVERRIDE_US.store(us, Ordering::Relaxed);
    LIVE_OVERRIDE_UNTIL.store(until, Ordering::Release);
    let interval = Duration::from_micros(us);
    tracing::info!(
        fps,
        ?interval,
        "frame interval: applied live frame_rate setting"
    );
    set_clock_interval(interval);
}

fn set_clock_interval(interval: Duration) {
    // A new interval starts from now, after the last tick handed out.
    let first = LAST
        .iter()
        .map(|t| t.load(Ordering::Relaxed))
        .max()
        .unwrap_or(0);
    *clock() = Some(Clock {
        start: Instant::now(),
        interval,
        first,
    });
}

fn effective_interval_us(asked_us: u32) -> Duration {
    let override_us = LIVE_OVERRIDE_US.load(Ordering::Relaxed);
    if override_us != 0
        && FRAME.load(Ordering::Relaxed) <= LIVE_OVERRIDE_UNTIL.load(Ordering::Acquire)
    {
        return Duration::from_micros(override_us);
    }
    if override_us != 0 {
        LIVE_OVERRIDE_US.store(0, Ordering::Relaxed);
    }
    match asked_us {
        0 => SIXTIETH,
        us => Duration::from_micros(u64::from(us)),
    }
}

fn clock() -> std::sync::MutexGuard<'static, Option<Clock>> {
    CLOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Device method: a frame every `length` microseconds. The period is how
/// many intervals a frame may take to reach the display (pipeline depth),
/// not part of the rate.
pub(crate) extern "system" fn set_interval(
    _: This,
    _output: This,
    length: u32,
    _period: u32,
    _flags: u32,
) -> HRESULT {
    let interval = effective_interval_us(length);
    tracing::info!(
        ?interval,
        asked_us = length,
        "frame interval: asked by the title"
    );
    set_clock_interval(interval);
    S_OK
}

/// The clock's interval now (a sixtieth before the title set one).
fn clock_interval() -> Duration {
    clock().as_ref().map_or(SIXTIETH, |c| c.interval)
}

/// Device method: events are scheduled at every tick.
pub(crate) extern "system" fn schedule(
    _: This,
    _kind: u32,
    _offset: u32,
    _list: *const u8,
    _flags: u32,
) -> HRESULT {
    S_OK
}

/// Frames begun so far (frame waits that ended).
pub fn current() -> u64 {
    FRAME.load(Ordering::Relaxed)
}

/// `LARP_FRAMES_AHEAD=auto|0|1|2|3|4`: CPU/GPU frame overlap. `auto`
/// selects two frames in flight on RDNA 4 (GPU executes N while the CPU
/// records N+1) and leaves the historical pacing on other adapters. `on`
/// is an alias for `2`; `off`/`0` disables this gate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FrameAhead {
    Auto,
    Count(u32),
}

impl FrameAhead {
    fn parse(value: Option<&std::ffi::OsStr>) -> Option<Self> {
        let said = value?.to_str()?.trim();
        if said.is_empty() || said.eq_ignore_ascii_case("auto") {
            return Some(Self::Auto);
        }
        if said.eq_ignore_ascii_case("on") {
            return Some(Self::Count(2));
        }
        if said.eq_ignore_ascii_case("off") {
            return Some(Self::Count(0));
        }
        said.parse::<u32>()
            .ok()
            .filter(|&n| n <= 4)
            .map(Self::Count)
    }

    const fn resolve(self, rdna4: bool) -> u32 {
        match self {
            Self::Auto => {
                if rdna4 {
                    2
                } else {
                    0
                }
            }
            Self::Count(n) => n,
        }
    }
}

fn configured_frames_ahead() -> u32 {
    static ASKED: OnceLock<FrameAhead> = OnceLock::new();
    let asked = *ASKED.get_or_init(|| {
        let raw = std::env::var_os("LARP_FRAMES_AHEAD");
        FrameAhead::parse(raw.as_deref()).unwrap_or_else(|| {
            if raw.is_some() {
                tracing::warn!(
                    ?raw,
                    "LARP_FRAMES_AHEAD: expected auto, on, off, or 0..=4; using auto"
                );
            }
            FrameAhead::Auto
        })
    });
    asked.resolve(larp_shader::emit::host_is_rdna4())
}

/// Effective frame depth, or zero when synchronous GPU timing or a frame
/// generator already owns presentation depth.
pub(crate) fn frames_ahead() -> u32 {
    let ahead = configured_frames_ahead();
    if ahead == 0 || !crate::host::late() {
        return 0;
    }
    if crate::dlssfg::running().is_some() || crate::xefg::presents() {
        return 0;
    }
    ahead
}

/// Recent asynchronous present submission tags. Eight entries bound memory
/// even if a title stops waiting for origin events; normal pacing needs only
/// the most recent `frames_ahead` (at most four).
#[derive(Default)]
struct Pipeline {
    presented: u64,
    recent: VecDeque<(u64, u64)>,
}

impl Pipeline {
    fn note(&mut self, flown: u64) {
        self.presented = self.presented.saturating_add(1);
        self.recent.push_back((self.presented, flown));
        if self.recent.len() > 8 {
            self.recent.pop_front();
        }
    }

    /// After P presents, starting another frame with `ahead` in flight
    /// requires present `P - ahead + 1` to have landed.
    fn due(&self, ahead: u32, finished: u64) -> Option<u64> {
        let ahead = u64::from(ahead);
        if ahead == 0 || self.presented < ahead {
            return None;
        }
        let target = self.presented - ahead + 1;
        let tag = self
            .recent
            .iter()
            .find(|&&(sequence, _)| sequence == target)
            .or_else(|| {
                self.recent
                    .front()
                    .filter(|&&(sequence, _)| sequence > target)
            })
            .map(|&(_, tag)| tag)?;
        (tag > finished).then_some(tag)
    }
}

static PIPELINE: Mutex<Pipeline> = Mutex::new(Pipeline {
    presented: 0,
    recent: VecDeque::new(),
});

/// An asynchronous present copy flew as host submission `flown`.
pub(crate) fn present_sent(flown: u64) {
    if flown == 0 || frames_ahead() == 0 {
        return;
    }
    PIPELINE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .note(flown);
}

/// At an origin event that begins a frame, wait for the oldest allowed
/// present. Never hold `PIPELINE` across the GPU wait.
fn wait_pipeline() {
    let ahead = frames_ahead();
    let mut pipeline = PIPELINE.lock().unwrap_or_else(|e| e.into_inner());
    if ahead == 0 {
        if pipeline.presented != 0 {
            *pipeline = Pipeline::default();
        }
        return;
    }
    let due = pipeline.due(ahead, crate::host::finished());
    drop(pipeline);
    if let Some(tag) = due {
        crate::host::wait_presented(tag);
    }
}

/// Per event kind (origin, vblank, flip and later kinds): the last tick a
/// wait for it ended on.
static LAST: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

fn last(kind: u32) -> &'static AtomicU64 {
    &LAST[(kind as usize).min(LAST.len() - 1)]
}

/// The next tick after now and after the last one a wait for `kind` ended
/// on (an event happens once per tick: a wait woken a little early must not
/// let the next one end on the same tick), and how long until it.
fn next_tick(kind: u32) -> (u64, Duration) {
    let mut clock = clock();
    let c = clock.get_or_insert_with(|| Clock {
        start: Instant::now(),
        interval: SIXTIETH,
        first: 0,
    });
    let elapsed = c.start.elapsed().as_nanos();
    let interval = c.interval.as_nanos().max(1);
    let tick =
        (c.first + (elapsed / interval + 1) as u64).max(last(kind).load(Ordering::Relaxed) + 1);
    let at = u128::from(tick - c.first) * interval;
    (
        tick,
        Duration::from_nanos(at.saturating_sub(elapsed) as u64),
    )
}

/// Device method: blocks until the next tick (or the time-out); an origin
/// wait then hands out the new frame's token. Other events keep the token
/// the title passes. Ticks are absolute (start plus whole intervals), so
/// lateness never accumulates.
pub(crate) extern "system" fn wait(
    _: This,
    kind: u32,
    timeout_ms: u32,
    _list: *const u8,
    flags: u32,
    token: *mut u64,
) -> HRESULT {
    larp_tracy::title_thread_name("title: waits for frame events");
    let _zones = crate::submitzones::enter(crate::submitzones::Place::FrameWait);
    let origin = kind == ORIGIN;
    let (mut tick, mut wait) = next_tick(kind);
    let limit = Duration::from_millis(u64::from(timeout_ms));
    // A poll: its time is up before the clock's next tick can come.
    let _timed = crate::framewaits::call(if limit < clock_interval() {
        crate::framewaits::Call::EventPoll
    } else {
        crate::framewaits::Call::EventWait
    });
    // A blocking wait for an event that has happened since the last wait
    // for it ended (a frame took longer than a tick) ends at once, on the
    // tick that passed: sleeping on to the next one cost 17 ms of every
    // 730 ms frame (one run: "2.0 frame waits sleeping 16.8 ms"). Polls (a
    // time-out shorter than a tick) answer as before.
    if limit >= wait && tick > last(kind).load(Ordering::Relaxed) + 1 {
        tick -= 1;
        wait = Duration::ZERO;
    }
    let wait_us = wait.min(limit).as_micros() as u64;
    crate::framewaits::slept(wait_us);
    crate::host::note_hitch_us(crate::host::HITCH_FRAME_WAIT, wait_us);
    let hr = if wait > limit {
        sleep_then_spin(limit);
        TIMEOUT
    } else {
        sleep_then_spin(wait);
        last(kind).fetch_max(tick, Ordering::Relaxed);
        S_OK
    };
    #[cfg(feature = "diagnostics")]
    {
        use crate::copystat::{C, add};
        add(C::PaceWaits, 1);
        add(C::PaceUs, wait.min(limit).as_micros() as u64);
    }
    // A frame begun on a time-out takes no tick: its flip still does.
    if origin && (hr == S_OK || flags & TOKEN_ON_TIMEOUT != 0) {
        // Only a call that actually begins a frame is gated; a non-blocking
        // origin poll without TOKEN_ON_TIMEOUT retains its timeout semantics.
        wait_pipeline();
        // Tokens count frames (consecutive), not ticks.
        let frame = FRAME.fetch_add(1, Ordering::Relaxed) + 1;
        // The title's frame as it begins one: the origin event's new token.
        larp_tracy::frame_mark_named!("title frame (origin event)");
        crate::host::tick();
        crate::cardmem::pressure_tick(frame);
        crate::stall::start();
        crate::reflex::submit_begin();
        if !token.is_null() {
            // SAFETY: checked non-null; the title passes its token.
            unsafe { token.write(frame) };
        }
    }
    #[cfg(feature = "diagnostics")]
    tracing::trace!(
        kind,
        timeout_ms,
        flags,
        hr,
        tick,
        wait_us = wait.as_micros() as u64,
        frame = current(),
        "frame wait: returned"
    );
    hr
}

/// Device method: no statistics are kept, so none are returned.
pub(crate) extern "system" fn statistics(
    _: This,
    _token: u64,
    _kinds: u32,
    count: *mut u32,
    _out: *mut u8,
) -> HRESULT {
    if !count.is_null() {
        // SAFETY: checked non-null.
        unsafe { count.write(0) };
    }
    S_OK
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_ahead_policy_defaults_to_two_only_on_rdna4() {
        let parse = |value: Option<&str>| FrameAhead::parse(value.map(std::ffi::OsStr::new));
        assert_eq!(parse(None), None);
        for value in [Some(""), Some("auto"), Some(" AUTO ")] {
            let mode = parse(value).expect("automatic mode");
            assert_eq!(mode, FrameAhead::Auto);
            assert_eq!(mode.resolve(true), 2);
            assert_eq!(mode.resolve(false), 0);
        }
        assert_eq!(parse(Some("on")), Some(FrameAhead::Count(2)));
        assert_eq!(parse(Some("off")), Some(FrameAhead::Count(0)));
        for n in 0..=4 {
            assert_eq!(parse(Some(&n.to_string())), Some(FrameAhead::Count(n)));
        }
        for invalid in ["5", "-1", "later", "2.0"] {
            assert_eq!(parse(Some(invalid)), None);
        }
    }

    #[test]
    fn frame_pipeline_waits_for_exact_older_present_only_while_unfinished() {
        let mut pipeline = Pipeline::default();
        pipeline.note(10);
        assert_eq!(pipeline.due(2, 0), None, "one present leaves room for N+1");
        pipeline.note(11);
        assert_eq!(pipeline.due(2, 9), Some(10));
        assert_eq!(pipeline.due(2, 10), None);
        pipeline.note(12);
        assert_eq!(pipeline.due(2, 10), Some(11));
        assert_eq!(pipeline.due(2, 11), None);
        assert_eq!(pipeline.due(1, 11), Some(12));
        assert_eq!(pipeline.due(0, 0), None);

        for tag in 13..=30 {
            pipeline.note(tag);
        }
        assert_eq!(pipeline.recent.len(), 8);
        assert_eq!(pipeline.due(2, 28), Some(29));
    }

    #[test]
    fn sleep_spin_split_keeps_zero_overhead_and_caps_spin_tail_at_1500us() {
        assert_eq!(
            sleep_spin_split(Duration::ZERO),
            (Duration::ZERO, Duration::ZERO)
        );
        assert_eq!(
            sleep_spin_split(Duration::from_micros(500)),
            (Duration::ZERO, Duration::from_micros(500))
        );
        assert_eq!(
            sleep_spin_split(Duration::from_micros(1500)),
            (Duration::ZERO, Duration::from_micros(1500))
        );
        assert_eq!(
            sleep_spin_split(Duration::from_micros(1501)),
            (Duration::from_micros(1), Duration::from_micros(1500))
        );
        assert_eq!(
            sleep_spin_split(SIXTIETH),
            (
                Duration::from_micros(16_667 - 1500),
                Duration::from_micros(1500)
            )
        );

        let t0 = Instant::now();
        sleep_then_spin(Duration::ZERO);
        assert!(t0.elapsed() < Duration::from_millis(5));

        sleep_then_spin(Duration::MAX);
    }

    #[test]
    fn live_fps_override_absorbs_stale_title_set_interval_during_commit() {
        let saved_frame = FRAME.load(Ordering::Relaxed);
        FRAME.store(100, Ordering::Relaxed);

        // Live 30 -> 60 change: stale 33.333ms from the title during commit is overridden to 16.667ms.
        apply_live_fps(Some(60));
        assert_eq!(effective_interval_us(33_333), Duration::from_micros(16_667));
        // Live 60 -> 30 change: stale 16.667ms is overridden to 33.333ms.
        apply_live_fps(Some(30));
        assert_eq!(effective_interval_us(16_667), Duration::from_micros(33_333));
        // Once the commit window passes, the title's own SetFrameIntervalX takes effect normally.
        FRAME.store(105, Ordering::Relaxed);
        assert_eq!(effective_interval_us(25_000), Duration::from_micros(25_000));

        apply_live_fps(None);
        FRAME.store(saved_frame, Ordering::Relaxed);
    }
}
