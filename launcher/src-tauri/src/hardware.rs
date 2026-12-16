use serde::Serialize;

/// Local GPU memory counters reported by DXGI (`IDXGIAdapter3`).
///
/// DXGI has no portable GPU temperature or core-clock counter. Those values
/// deliberately stay out of this contract instead of being inferred from WMI
/// thermal zones or marketing specifications.
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoMemory {
    pub used_bytes: u64,
    pub budget_bytes: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hardware {
    pub gpu: Option<String>,
    pub vendor_id: Option<u32>,
    /// DXGI PCI device id: lets the UI classify AMD generations natively
    /// (Navi 48 / Navi 44 = RDNA 4) instead of relying on the marketing name.
    pub device_id: Option<u32>,
    pub vram_bytes: Option<usize>,
    pub memory: Option<VideoMemory>,
    logical_cores: usize,
    os: String,
}

/// Lower rank wins. AMD is preferred over another high-performance adapter
/// on hybrid/multi-GPU systems; non-AMD hardware remains a diagnostic fallback.
fn adapter_rank(vendor_id: u32, software: bool, dedicated_bytes: usize) -> Option<u8> {
    if software || dedicated_bytes == 0 {
        return None;
    }
    Some(if vendor_id == 0x1002 { 0 } else { 1 })
}

#[cfg(windows)]
fn preferred_adapter() -> Option<(
    windows::Win32::Graphics::Dxgi::IDXGIAdapter1,
    windows::Win32::Graphics::Dxgi::DXGI_ADAPTER_DESC1,
)> {
    use windows::{
        Win32::Graphics::Dxgi::{
            CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
            IDXGIAdapter1, IDXGIFactory1, IDXGIFactory6,
        },
        core::Interface,
    };

    // SAFETY: COM objects are created and queried through their typed windows
    // interfaces; every fallible FFI call is checked before its output is used.
    unsafe {
        let factory = CreateDXGIFactory1::<IDXGIFactory1>().ok()?;
        let preferred = factory.cast::<IDXGIFactory6>().ok();
        (0..)
            .map_while(|index| {
                preferred
                    .as_ref()
                    .map_or_else(
                        || factory.EnumAdapters1(index),
                        |factory| {
                            factory.EnumAdapterByGpuPreference::<IDXGIAdapter1>(
                                index,
                                DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
                            )
                        },
                    )
                    .ok()
            })
            .filter_map(|adapter| adapter.GetDesc1().ok().map(|desc| (adapter, desc)))
            .filter_map(|item| {
                let desc = &item.1;
                adapter_rank(
                    desc.VendorId,
                    desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0,
                    desc.DedicatedVideoMemory,
                )
                .map(|rank| (rank, item))
            })
            .min_by_key(|(rank, _)| *rank)
            .map(|(_, item)| item)
    }
}

#[cfg(windows)]
pub fn video_memory() -> Option<VideoMemory> {
    use windows::{
        Win32::Graphics::Dxgi::{
            DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_QUERY_VIDEO_MEMORY_INFO, IDXGIAdapter3,
        },
        core::Interface,
    };

    let (adapter, _) = preferred_adapter()?;
    let adapter3 = adapter.cast::<IDXGIAdapter3>().ok()?;
    let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
    // SAFETY: `info` is a valid, writable output structure and node zero is
    // the single display node used by the standard DX12 adapter path.
    unsafe {
        adapter3
            .QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut info)
            .ok()?;
    }
    Some(VideoMemory {
        used_bytes: info.CurrentUsage,
        budget_bytes: info.Budget,
    })
}

#[cfg(not(windows))]
pub fn video_memory() -> Option<VideoMemory> {
    None
}

#[cfg(windows)]
pub fn detect() -> Hardware {
    use windows::{
        Wdk::System::SystemServices::RtlGetVersion,
        Win32::System::SystemInformation::OSVERSIONINFOW,
    };

    let mut version = OSVERSIONINFOW {
        dwOSVersionInfoSize: std::mem::size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    let adapter = preferred_adapter();
    let memory = adapter.as_ref().and_then(|(adapter, _)| {
        use windows::{
            Win32::Graphics::Dxgi::{
                DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_QUERY_VIDEO_MEMORY_INFO, IDXGIAdapter3,
            },
            core::Interface,
        };
        let adapter3 = adapter.cast::<IDXGIAdapter3>().ok()?;
        let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
        // SAFETY: as in `video_memory`; failure simply leaves memory unknown.
        unsafe {
            adapter3
                .QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut info)
                .ok()?;
        }
        Some(VideoMemory {
            used_bytes: info.CurrentUsage,
            budget_bytes: info.Budget,
        })
    });
    // ntdll fills the sized version structure.
    let os = if unsafe { RtlGetVersion(&mut version) }.is_ok() {
        let name = if version.dwBuildNumber >= 22000 {
            "Windows 11"
        } else {
            "Windows"
        };
        format!(
            "{name} · {}.{}.{}",
            version.dwMajorVersion, version.dwMinorVersion, version.dwBuildNumber
        )
    } else {
        "Windows".into()
    };
    Hardware {
        gpu: adapter.as_ref().map(|(_, desc)| {
            String::from_utf16_lossy(&desc.Description)
                .trim_end_matches('\0')
                .to_owned()
        }),
        vendor_id: adapter.as_ref().map(|(_, desc)| desc.VendorId),
        device_id: adapter.as_ref().map(|(_, desc)| desc.DeviceId),
        vram_bytes: adapter.map(|(_, desc)| desc.DedicatedVideoMemory),
        memory,
        logical_cores: std::thread::available_parallelism().map_or(1, usize::from),
        os,
    }
}

#[cfg(not(windows))]
pub fn detect() -> Hardware {
    Hardware {
        gpu: None,
        vendor_id: None,
        device_id: None,
        vram_bytes: None,
        memory: None,
        logical_cores: std::thread::available_parallelism().map_or(1, usize::from),
        os: std::env::consts::OS.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::adapter_rank;

    #[test]
    fn amd_wins_over_other_hardware_but_software_never_does() {
        assert_eq!(adapter_rank(0x1002, false, 16 << 30), Some(0));
        assert_eq!(adapter_rank(0x10de, false, 16 << 30), Some(1));
        assert_eq!(adapter_rank(0x1002, true, 16 << 30), None);
        assert_eq!(adapter_rank(0x1002, false, 0), None);
    }
}
