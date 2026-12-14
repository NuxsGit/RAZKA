use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock, TryLockError};

use windows::Win32::Graphics::Direct3D12::{D3D12_RESOURCE_DIMENSION_BUFFER, ID3D12Resource};

fn enabled(var: &str) -> bool {
    // The other render options remain opt-in. They are independent of slot locking.
    std::env::var(var).is_ok_and(|v| matches!(v.trim(), "1" | "on" | "true"))
}

pub(crate) fn release_held() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| enabled("LARP_OPT_RELEASE_HELD"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReaperPolicy {
    Auto,
    On,
    Off,
}

impl ReaperPolicy {
    fn parse(value: Option<&std::ffi::OsStr>) -> Self {
        match larp_core::switch::word_in("LARP_REAPER", value, &REAPER_WORDS) {
            None | Some("auto") => Self::Auto,
            Some("1" | "on" | "true" | "yes") => Self::On,
            Some("0" | "off" | "false" | "no") => Self::Off,
            Some(_) => unreachable!("REAPER_WORDS and the match arms must agree"),
        }
    }

    const fn active(self, rdna4: bool, legacy: bool) -> bool {
        match self {
            Self::Auto => rdna4 || legacy,
            Self::On => true,
            Self::Off => false,
        }
    }
}

const REAPER_WORDS: [&str; 9] = ["auto", "1", "on", "true", "yes", "0", "off", "false", "no"];

/// `LARP_REAPER=auto|on|off`: offload fence-complete retirement to
/// `larp-reaper`. `auto` selects RDNA 4, and preserves the historical
/// coupling for callers that explicitly enabled `LARP_OPT_RELEASE_HELD`
/// without coupling the two features for new RDNA 4 runs.
pub(crate) fn reaper_enabled() -> bool {
    static POLICY: OnceLock<ReaperPolicy> = OnceLock::new();
    let policy =
        *POLICY.get_or_init(|| ReaperPolicy::parse(std::env::var_os("LARP_REAPER").as_deref()));
    policy.active(larp_shader::emit::host_is_rdna4(), release_held())
}

// Streaming bursts can touch several thousand descriptors in one drain.
// Allocate the padded locks directly on the heap (256 KiB at most).
const STRIPES: usize = 4096;

#[repr(align(64))]
struct Stripe(Mutex<()>);

pub(crate) struct Striped {
    locks: Box<[Stripe]>,
    keys: Box<[AtomicU64]>,
}

/// The record keys of a host heap. All changes to a slot go through its
/// guard, which also protects the D3D12 descriptor and its registry state.
pub(crate) enum Made {
    Single(Mutex<Vec<u64>>),
    Striped(Box<Striped>),
}

pub(crate) enum MadeSlot<'a> {
    Single(MutexGuard<'a, Vec<u64>>, usize),
    Striped {
        _lock: MutexGuard<'a, ()>,
        key: &'a AtomicU64,
    },
}

impl Made {
    pub(crate) fn new(count: usize) -> Self {
        // Zooming rewrites thousands of texture views while the submission
        // thread drains earlier writes. Serialize by slot, so an unrelated
        // view cannot block the whole heap. Keep the old path for A/B tests.
        static STRIPED: OnceLock<bool> = OnceLock::new();
        let striped = *STRIPED.get_or_init(|| {
            !std::env::var("LARP_VIEW_STRIPES")
                .is_ok_and(|v| matches!(v.trim(), "0" | "off" | "false"))
        });
        Self::with_stripes(count, striped)
    }

    fn with_stripes(count: usize, striped: bool) -> Self {
        if striped {
            Self::Striped(Box::new(Striped {
                locks: (0..count.min(STRIPES))
                    .map(|_| Stripe(Mutex::new(())))
                    .collect(),
                keys: (0..count).map(|_| AtomicU64::new(0)).collect(),
            }))
        } else {
            Self::Single(Mutex::new(vec![0; count]))
        }
    }

    pub(crate) fn lock(&self, index: u32) -> MadeSlot<'_> {
        let index = index as usize;
        match self {
            Self::Single(keys) => MadeSlot::Single(lock(keys), index),
            Self::Striped(table) => MadeSlot::Striped {
                _lock: lock(&table.locks[index % STRIPES].0),
                key: &table.keys[index],
            },
        }
    }

    pub(crate) fn try_lock(&self, index: u32) -> Option<MadeSlot<'_>> {
        let index = index as usize;
        match self {
            Self::Single(keys) => Some(MadeSlot::Single(try_lock(keys)?, index)),
            Self::Striped(table) => Some(MadeSlot::Striped {
                _lock: try_lock(&table.locks[index % STRIPES].0)?,
                key: &table.keys[index],
            }),
        }
    }
}

impl MadeSlot<'_> {
    pub(crate) fn get(&self) -> u64 {
        match self {
            Self::Single(keys, index) => keys[*index],
            Self::Striped { key, .. } => key.load(Relaxed),
        }
    }

    pub(crate) fn set(&mut self, value: u64) {
        match self {
            Self::Single(keys, index) => keys[*index] = value,
            Self::Striped { key, .. } => key.store(value, Relaxed),
        }
    }
}

#[cfg(test)]
mod made_tests {
    use super::{Made, STRIPES};

    #[test]
    fn unrelated_slots_can_progress_without_exposing_a_write_in_flight() {
        let made = Made::with_stripes(STRIPES + 1, true);
        let mut first = made.lock(0);
        first.set(0x1234_5678_9abc_def0);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                assert!(made.try_lock(0).is_none());
                assert!(made.try_lock(STRIPES as u32).is_none());
                made.try_lock(1).expect("independent slot").set(123);
            });
        });
        drop(first);
        made.lock(STRIPES as u32).set(456);
        assert_eq!(made.lock(0).get(), 0x1234_5678_9abc_def0);
        assert_eq!(made.lock(1).get(), 123);
        assert_eq!(made.lock(STRIPES as u32).get(), 456);
    }

    #[test]
    fn single_lock_still_serializes_slots_and_preserves_keys() {
        let made = Made::with_stripes(2, false);
        let mut first = made.lock(0);
        first.set(42);
        std::thread::scope(|scope| {
            scope.spawn(|| assert!(made.try_lock(1).is_none()));
        });
        drop(first);
        assert_eq!(made.lock(0).get(), 42);
        assert_eq!(made.lock(1).get(), 0);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn try_lock<T>(mutex: &Mutex<T>) -> Option<MutexGuard<'_, T>> {
    match mutex.try_lock() {
        Ok(guard) => Some(guard),
        Err(TryLockError::Poisoned(e)) => Some(e.into_inner()),
        Err(TryLockError::WouldBlock) => None,
    }
}

/// State shared by the slot locks. A buffer word can contain bits from
/// several stripes, so membership changes are atomic.
pub(crate) struct Mirror {
    strides: Box<[AtomicU32]>,
    buffers: Box<[AtomicU64]>,
}

impl Mirror {
    pub(crate) fn new(words: usize, slots: usize) -> Option<Box<Self>> {
        static ENABLED: OnceLock<bool> = OnceLock::new();
        ENABLED
            .get_or_init(|| enabled("LARP_OPT_VIEW_MIRROR"))
            .then(|| {
                Box::new(Self {
                    strides: (0..words).map(|_| AtomicU32::new(0)).collect(),
                    buffers: (0..slots.div_ceil(64)).map(|_| AtomicU64::new(0)).collect(),
                })
            })
    }

    /// Only the slot's holder writes its word, both here and in the WC mapping.
    pub(crate) fn stride_changes(&self, index: u32, value: u32) -> bool {
        let cached = &self.strides[index as usize];
        if cached.load(Relaxed) == value {
            return false;
        }
        cached.store(value, Relaxed);
        true
    }

    pub(crate) fn is_buffer(&self, index: u32) -> bool {
        self.buffers[index as usize / 64].load(Relaxed) & (1 << (index % 64)) != 0
    }

    pub(crate) fn set_buffer(&self, index: u32, on: bool) {
        let word = &self.buffers[index as usize / 64];
        let bit = 1 << (index % 64);
        if on {
            word.fetch_or(bit, Relaxed);
        } else {
            word.fetch_and(!bit, Relaxed);
        }
    }
}

const MOST_OBJECTS: usize = 16_384;
const MOST_BYTES: u64 = 64 << 20;
const SLICE: usize = 256;

struct Reaped {
    object: crate::host::Retired,
    /// Admission weight, capped at `MOST_BYTES` so one oversized resource
    /// can occupy an empty backlog without overflowing its accounting.
    bytes: u64,
}

struct Backlog {
    pending: VecDeque<Reaped>,
    objects: usize,
    bytes: u64,
}

static BACKLOG: Mutex<Backlog> = Mutex::new(Backlog {
    pending: VecDeque::new(),
    objects: 0,
    bytes: 0,
});
static WAKE: Condvar = Condvar::new();

fn last_bytes(object: &crate::host::Retired) -> u64 {
    let Some(resource) = object.0.downcast_ref::<ID3D12Resource>() else {
        return 0;
    };
    if crate::host::references(resource) != 1 {
        return 0;
    }
    // SAFETY: a live resource.
    let desc = unsafe { resource.GetDesc() };
    if desc.Dimension == D3D12_RESOURCE_DIMENSION_BUFFER {
        return desc.Width.min(MOST_BYTES);
    }
    let texels = desc.Width * u64::from(desc.Height) * u64::from(desc.DepthOrArraySize);
    (texels * 4 * if desc.MipLevels > 1 { 4 } else { 3 } / 3).min(MOST_BYTES)
}

/// Whether an item of `bytes` (already capped at `MOST_BYTES`) fits. An
/// oversized item admitted to an empty queue weighs `MOST_BYTES` and drains
/// as a solo batch instead of releasing a large COM resource on the submit
/// thread. Zero-weight wrappers remain bounded by `MOST_OBJECTS`.
fn admits(objects: usize, queued_bytes: u64, bytes: u64) -> bool {
    debug_assert!(queued_bytes <= MOST_BYTES && bytes <= MOST_BYTES);
    objects < MOST_OBJECTS && (objects == 0 || bytes <= MOST_BYTES - queued_bytes)
}

fn reaper() {
    use windows::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
    };
    tracing::info!("resource reaper: worker started for fence-complete retirements");
    // SAFETY: sets the priority of this worker only.
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
    let mut slice = Vec::with_capacity(SLICE);
    loop {
        {
            let mut backlog = lock(&BACKLOG);
            while backlog.pending.is_empty() {
                backlog = WAKE.wait(backlog).unwrap_or_else(|e| e.into_inner());
            }
            let count = backlog.pending.len().min(SLICE);
            slice.extend(backlog.pending.drain(..count));
        }
        let count = slice.len();
        let bytes: u64 = slice.iter().map(|r: &Reaped| r.bytes).sum();
        for item in slice.drain(..) {
            drop(item.object);
        }
        crate::host::invalidate_target_views();
        {
            let mut backlog = lock(&BACKLOG);
            backlog.objects -= count;
            backlog.bytes -= bytes;
        }
        std::thread::yield_now();
    }
}

/// Drop fence-complete objects and their D3D12 resources on the worker
/// whenever its backlog has room. A full backlog or unavailable worker
/// falls back to dropping here, outside the host's retirement locks.
pub(crate) fn reap(objects: impl IntoIterator<Item = crate::host::Retired>) {
    let mut objects = objects.into_iter().peekable();
    if objects.peek().is_none() {
        return;
    }
    static STARTED: OnceLock<bool> = OnceLock::new();
    if !*STARTED.get_or_init(|| {
        std::thread::Builder::new()
            .name("larp-reaper".into())
            .spawn(reaper)
            .inspect_err(
                |e| tracing::warn!(error = %e, "could not start the D3D12 resource reaper"),
            )
            .is_ok()
    }) {
        return;
    }
    let items: Vec<_> = objects
        .map(|object| Reaped {
            bytes: last_bytes(&object),
            object,
        })
        .collect();
    let mut overflow = Vec::new();
    let mut backlog = lock(&BACKLOG);
    for item in items {
        if !admits(backlog.objects, backlog.bytes, item.bytes) {
            overflow.push(item);
            continue;
        }
        backlog.objects += 1;
        backlog.bytes += item.bytes;
        backlog.pending.push_back(item);
    }
    let wake = !backlog.pending.is_empty();
    drop(backlog);
    if wake {
        WAKE.notify_one();
    }
    drop(overflow);
}

#[cfg(test)]
mod reaper_tests {
    use super::{MOST_BYTES, MOST_OBJECTS, ReaperPolicy, admits};
    use std::ffi::OsStr;

    #[test]
    fn policy_preserves_fallbacks_and_the_legacy_opt_in() {
        let parse = |value: Option<&str>| ReaperPolicy::parse(value.map(OsStr::new));
        for value in [None, Some(""), Some("auto")] {
            let policy = parse(value);
            assert_eq!(policy, ReaperPolicy::Auto);
            assert!(policy.active(true, false));
            assert!(!policy.active(false, false));
            assert!(
                policy.active(false, true),
                "legacy LARP_OPT_RELEASE_HELD also used the reaper"
            );
        }
        assert!(parse(Some("on")).active(false, false));
        assert!(
            !parse(Some("off")).active(true, true),
            "an explicit off wins over both defaults"
        );
    }

    #[test]
    fn bounded_backlog_admits_an_oversized_solo_resource_without_underflow() {
        assert!(admits(0, 0, MOST_BYTES));
        assert!(!admits(1, MOST_BYTES, 1));
        assert!(
            admits(1, MOST_BYTES, 0),
            "wrappers are still object-bounded"
        );
        assert!(!admits(MOST_OBJECTS, 0, 0));
        assert!(admits(2, MOST_BYTES / 2, MOST_BYTES / 2));
        assert!(!admits(2, MOST_BYTES / 2, MOST_BYTES / 2 + 1));
    }

    #[test]
    fn worker_drops_type_erased_wrappers_not_only_resources() {
        struct Signal(Option<std::sync::mpsc::Sender<std::thread::ThreadId>>);
        impl Drop for Signal {
            fn drop(&mut self) {
                let _ = self
                    .0
                    .take()
                    .expect("signalled once")
                    .send(std::thread::current().id());
            }
        }

        let caller = std::thread::current().id();
        let (sent, received) = std::sync::mpsc::channel();
        super::reap([crate::host::Retired(Box::new(Signal(Some(sent))))]);
        let dropped_by = received
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("the reaper drops a non-resource wrapper");
        assert_ne!(dropped_by, caller);
    }
}
