//! Process-wide `D3D12_OPTIONS16::GPUUploadHeapSupported` detection and the
//! policy for CPU writes directly into fed heaps and buffer-object copies.
//!
//! `LARP_HEAP_DIRECT` and `LARP_OBJECT_DIRECT` each accept `auto` (the
//! default), `on`/`1` and `off`/`0`. `auto` enables direct writes only on an
//! AMD RDNA 3/4 adapter when the driver reports GPU upload heaps; older GPUs
//! keep the staged-copy path. `on` retains the explicit opt-in for any adapter
//! whose runtime reports support. Allocation and mapping failures still fall
//! back at their call sites.

use std::ffi::OsStr;
use std::sync::OnceLock;

use windows::Win32::Graphics::Direct3D12::{
    D3D12_FEATURE_D3D12_OPTIONS16, D3D12_FEATURE_DATA_D3D12_OPTIONS16, ID3D12Device,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Policy {
    Auto,
    On,
    Off,
}

impl Policy {
    fn read(name: &str) -> Self {
        Self::parse(name, std::env::var_os(name).as_deref())
    }

    fn parse(name: &str, value: Option<&OsStr>) -> Self {
        match larp_core::switch::word_in(name, value, &WORDS) {
            None | Some("auto") => Self::Auto,
            Some("1" | "on" | "true" | "yes") => Self::On,
            Some("0" | "off" | "false" | "no") => Self::Off,
            Some(_) => unreachable!("WORDS and the match arms must agree"),
        }
    }

    const fn active(self, supported: bool, rdna3_or_4: bool) -> bool {
        match self {
            Self::Auto => supported && rdna3_or_4,
            Self::On => supported,
            Self::Off => false,
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::On => "on",
            Self::Off => "off",
        }
    }
}

const WORDS: [&str; 9] = ["auto", "1", "on", "true", "yes", "0", "off", "false", "no"];

struct Settings {
    supported: bool,
    rdna3_or_4: bool,
    heap: Policy,
    object: Policy,
}

static SETTINGS: OnceLock<Settings> = OnceLock::new();

/// Queries OPTIONS16 once and resolves both direct-write switches before any
/// host worker or upload resource is made.
pub(crate) fn initialize(device: &ID3D12Device, rdna3_or_4: bool) {
    let _ = SETTINGS.get_or_init(|| {
        let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS16::default();
        // SAFETY: `options` is a plain output structure of exactly the size
        // passed to CheckFeatureSupport.
        let query = unsafe {
            device.CheckFeatureSupport(
                D3D12_FEATURE_D3D12_OPTIONS16,
                (&raw mut options).cast(),
                size_of_val(&options) as u32,
            )
        };
        let query_ok = query.is_ok();
        let supported = query_ok && options.GPUUploadHeapSupported.as_bool();
        let heap = Policy::read("LARP_HEAP_DIRECT");
        let object = Policy::read("LARP_OBJECT_DIRECT");
        tracing::info!(
            options16 = query_ok,
            gpu_upload_heap = supported,
            rdna3_or_4,
            heap_policy = heap.name(),
            heap_direct = heap.active(supported, rdna3_or_4),
            object_policy = object.name(),
            object_direct = object.active(supported, rdna3_or_4),
            "host memory: GPU upload heap policy"
        );
        if !supported {
            for (name, policy) in [("LARP_HEAP_DIRECT", heap), ("LARP_OBJECT_DIRECT", object)] {
                if policy == Policy::On {
                    tracing::warn!(
                        name,
                        "GPU upload heaps are unavailable; using the staged-copy fallback"
                    );
                }
            }
        }
        Settings {
            supported,
            rdna3_or_4,
            heap,
            object,
        }
    });
}

pub(crate) fn supported() -> bool {
    SETTINGS.get().is_some_and(|s| s.supported)
}

pub(crate) fn heap_direct() -> bool {
    SETTINGS
        .get()
        .is_some_and(|s| s.heap.active(s.supported, s.rdna3_or_4))
}

pub(crate) fn object_direct() -> bool {
    SETTINGS
        .get()
        .is_some_and(|s| s.object.active(s.supported, s.rdna3_or_4))
}

/// Drains this thread's write-combining stores before a command queue can
/// read any GPU-upload scratch or table written on it. Cross-thread direct
/// writes already fence before publishing their write epoch.
#[inline]
pub(crate) fn drain_writes() {
    if !supported() {
        return;
    }
    #[cfg(target_arch = "x86_64")]
    // SAFETY: SFENCE orders this processor's stores and accesses no memory.
    unsafe {
        std::arch::x86_64::_mm_sfence();
    }
    #[cfg(not(target_arch = "x86_64"))]
    std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::Policy;
    use std::ffi::OsStr;

    fn policy(value: Option<&str>) -> Policy {
        Policy::parse("LARP_TEST_DIRECT", value.map(OsStr::new))
    }

    #[test]
    fn auto_requires_rdna3_or_newer_and_driver_reported_gpu_upload_heaps() {
        for value in [None, Some(""), Some("auto"), Some(" AUTO ")] {
            let p = policy(value);
            assert_eq!(p, Policy::Auto);
            assert!(p.active(true, true));
            assert!(!p.active(false, true));
            assert!(!p.active(true, false));
            assert!(!p.active(false, false));
        }
    }

    #[test]
    fn explicit_on_and_off_keep_the_legacy_overrides() {
        for value in ["1", "on", "TRUE", " yes "] {
            let p = policy(Some(value));
            assert_eq!(p, Policy::On);
            assert!(p.active(true, false));
            assert!(
                !p.active(false, true),
                "unsupported hardware must still fall back"
            );
        }
        for value in ["0", "off", "FALSE", " no "] {
            let p = policy(Some(value));
            assert_eq!(p, Policy::Off);
            assert!(!p.active(true, true));
        }
    }

    #[test]
    fn an_unknown_word_is_ignored_as_auto() {
        assert_eq!(policy(Some("sometimes")), Policy::Auto);
    }
}
