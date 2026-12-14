//! RDNA 4 shader capability probing and the `LARP_RDNA4_SHADER` policy.
//!
//! Device ids identify the architecture; D3D12 feature queries remain the
//! authority for every instruction family the profile emits. `auto` selects
//! the profile only on RDNA 4 with the complete core feature set. `on` also
//! permits a compatible future/unknown adapter for diagnostics, never one
//! missing a queried capability.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

/// D3D12 shader capabilities relevant to the RDNA 4 lowering.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Features {
    pub wave_min: u32,
    pub wave_max: u32,
    pub wave_ops: bool,
    pub native_fp16: bool,
    pub int64: bool,
    pub atomic64_typed: bool,
    pub atomic64_shared: bool,
    pub atomic64_heap: bool,
}

impl Features {
    /// Every capability used by the common RDNA 4 profile. Individual 64-bit
    /// atomic locations are reported separately because a shader uses only
    /// the resource kinds its console program contains.
    pub fn supports_profile(self) -> bool {
        self.wave_ops
            && self.wave_min != 0
            && self.wave_min <= 64
            && self.wave_max >= 64
            && self.native_fp16
            && self.int64
    }

    /// Compact process-global representation; wave counts are capped at 255
    /// (D3D12's architectural maximum wave size is below that).
    fn pack(self) -> u64 {
        u64::from(self.wave_min.min(255))
            | u64::from(self.wave_max.min(255)) << 8
            | u64::from(self.wave_ops) << 16
            | u64::from(self.native_fp16) << 17
            | u64::from(self.int64) << 18
            | u64::from(self.atomic64_typed) << 19
            | u64::from(self.atomic64_shared) << 20
            | u64::from(self.atomic64_heap) << 21
    }

    fn unpack(bits: u64) -> Self {
        let bit = |n: u32| (bits & (1u64 << n)) != 0u64;
        Self {
            wave_min: (bits & 0xff) as u32,
            wave_max: ((bits >> 8) & 0xff) as u32,
            wave_ops: bit(16),
            native_fp16: bit(17),
            int64: bit(18),
            atomic64_typed: bit(19),
            atomic64_shared: bit(20),
            atomic64_heap: bit(21),
        }
    }
}

/// `LARP_RDNA4_SHADER` (`auto` when unset).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Auto,
    On,
    Off,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::On => "on",
            Self::Off => "off",
        }
    }

    fn resolve(self, rdna4: bool, features: Features) -> bool {
        match self {
            Self::Off => false,
            Self::On => features.supports_profile(),
            Self::Auto => rdna4 && features.supports_profile(),
        }
    }
}

fn parse(value: Option<&str>) -> (Mode, Option<String>) {
    let Some(value) = value else {
        return (Mode::Auto, None);
    };
    let value = value.trim();
    match value.to_ascii_lowercase().as_str() {
        "" | "auto" => (Mode::Auto, None),
        "1" | "on" | "true" | "yes" => (Mode::On, None),
        "0" | "off" | "false" | "no" => (Mode::Off, None),
        _ => (Mode::Auto, Some(value.to_owned())),
    }
}

fn policy() -> (Mode, Option<&'static str>) {
    static POLICY: OnceLock<(Mode, Option<&'static str>)> = OnceLock::new();
    *POLICY.get_or_init(|| {
        let value = std::env::var("LARP_RDNA4_SHADER").ok();
        let (mode, unknown) = parse(value.as_deref());
        (mode, unknown.map(|v| &*Box::leak(v.into_boxed_str())))
    })
}

static HOST_FEATURES: AtomicU64 = AtomicU64::new(0);

/// Records the selected adapter's queried shader features before any shader
/// translation or disk-cache key is built.
pub fn set_features(features: Features) {
    HOST_FEATURES.store(features.pack(), Ordering::Release);
}

/// The selected adapter's features (zero/default before host creation).
pub fn features() -> Features {
    Features::unpack(HOST_FEATURES.load(Ordering::Acquire))
}

/// The configured policy, read once.
pub fn mode() -> Mode {
    policy().0
}

/// An unrecognised environment value, for the host's one warning at startup.
pub fn unknown_setting() -> Option<&'static str> {
    policy().1
}

#[cfg(test)]
thread_local! {
    static TEST_ENABLED: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
pub(crate) fn with_test_enabled<R>(on: bool, f: impl FnOnce() -> R) -> R {
    let previous = TEST_ENABLED.replace(Some(on));
    let result = f();
    TEST_ENABLED.set(previous);
    result
}

/// Whether translations may emit the RDNA 4 profile.
pub fn enabled() -> bool {
    #[cfg(test)]
    if let Some(on) = TEST_ENABLED.get() {
        return on;
    }
    mode().resolve(super::lower::host_is_rdna4(), features())
}

/// Stable disk-cache discriminator: resolved profile, architecture identity,
/// and all capabilities that can select an instruction family.
pub fn cache_key() -> u64 {
    features().pack() | u64::from(super::lower::host_is_rdna4()) << 62 | u64::from(enabled()) << 63
}

/// Queries D3D12 directly; failed/older queries leave their fields false and
/// therefore fail closed in [`Features::supports_profile`].
#[cfg(all(windows, feature = "host"))]
pub fn probe(device: &windows::Win32::Graphics::Direct3D12::ID3D12Device) -> Features {
    use windows::Win32::Graphics::Direct3D12::*;

    let mut o1 = D3D12_FEATURE_DATA_D3D12_OPTIONS1::default();
    let mut o4 = D3D12_FEATURE_DATA_D3D12_OPTIONS4::default();
    let mut o9 = D3D12_FEATURE_DATA_D3D12_OPTIONS9::default();
    let mut o11 = D3D12_FEATURE_DATA_D3D12_OPTIONS11::default();
    // SAFETY: each query receives a writable structure of its exact type.
    unsafe {
        let _ = device.CheckFeatureSupport(
            D3D12_FEATURE_D3D12_OPTIONS1,
            (&raw mut o1).cast(),
            size_of_val(&o1) as u32,
        );
        let _ = device.CheckFeatureSupport(
            D3D12_FEATURE_D3D12_OPTIONS4,
            (&raw mut o4).cast(),
            size_of_val(&o4) as u32,
        );
        let _ = device.CheckFeatureSupport(
            D3D12_FEATURE_D3D12_OPTIONS9,
            (&raw mut o9).cast(),
            size_of_val(&o9) as u32,
        );
        let _ = device.CheckFeatureSupport(
            D3D12_FEATURE_D3D12_OPTIONS11,
            (&raw mut o11).cast(),
            size_of_val(&o11) as u32,
        );
    }
    Features {
        wave_min: o1.WaveLaneCountMin,
        wave_max: o1.WaveLaneCountMax,
        wave_ops: o1.WaveOps.as_bool(),
        native_fp16: o4.Native16BitShaderOpsSupported.as_bool(),
        int64: o1.Int64ShaderOps.as_bool(),
        // Typed-resource and groupshared 64-bit atomics are reported by
        // D3D12_OPTIONS9; OPTIONS11 only covers descriptor-heap resources.
        atomic64_typed: o9.AtomicInt64OnTypedResourceSupported.as_bool(),
        atomic64_shared: o9.AtomicInt64OnGroupSharedSupported.as_bool(),
        atomic64_heap: o11.AtomicInt64OnDescriptorHeapResourceSupported.as_bool(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rdna4() -> Features {
        Features {
            wave_min: 32,
            wave_max: 64,
            wave_ops: true,
            native_fp16: true,
            int64: true,
            atomic64_typed: true,
            atomic64_shared: true,
            atomic64_heap: true,
        }
    }

    #[test]
    fn policy_requires_rdna4_in_auto_and_never_invents_capabilities() {
        assert!(Mode::Auto.resolve(true, rdna4()));
        assert!(!Mode::Auto.resolve(false, rdna4()));
        assert!(Mode::On.resolve(false, rdna4()));
        assert!(!Mode::Off.resolve(true, rdna4()));

        for change in 0..6 {
            let mut f = rdna4();
            match change {
                0 => f.wave_ops = false,
                1 => f.wave_min = 0,
                2 => f.wave_max = 32,
                3 => f.native_fp16 = false,
                4 => f.int64 = false,
                _ => f.wave_min = 128,
            }
            assert!(!f.supports_profile(), "change {change}");
            assert!(!Mode::On.resolve(true, f));
        }
    }

    #[test]
    fn parser_and_feature_roundtrip_are_deterministic() {
        for value in [None, Some(""), Some(" AUTO ")] {
            assert_eq!(parse(value), (Mode::Auto, None));
        }
        assert_eq!(parse(Some("on")), (Mode::On, None));
        assert_eq!(parse(Some("0")), (Mode::Off, None));
        assert_eq!(parse(Some("perhaps")), (Mode::Auto, Some("perhaps".into())));

        let f = rdna4();
        assert_eq!(Features::unpack(f.pack()), f);
        let without_heap = Features {
            atomic64_heap: false,
            ..f
        };
        assert_ne!(without_heap.pack(), f.pack());
        assert!(without_heap.supports_profile());
    }
}
