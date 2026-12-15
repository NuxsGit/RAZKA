<div align="center">

# ⚡ RAZKA — AMD Radeon

**Experimental AMD Radeon (RDNA 2 / RDNA 3 / RDNA 4) Fork of [VODKA](https://github.com/skuza-oss/vodka)**

[![Status](https://img.shields.io/badge/Status-v0.26.x%20Active-ED1C24?style=for-the-badge)](#development-roadmap)
[![Target](https://img.shields.io/badge/Target-RX%209060%20XT%20%7C%2090%20FPS%20Native-ED1C24?style=for-the-badge&logo=amd&logoColor=white)](#performance)
[![Direct3D 12](https://img.shields.io/badge/Direct3D%2012-Agility%20SDK%201.620.2-0078D4?style=for-the-badge)](#requirements)
[![License](https://img.shields.io/badge/License-GPL--3.0--or--later-blue?style=for-the-badge)](LICENSE)

[RAZKA GitHub](https://github.com/NuxsGit/RAZKA) · [Releases](https://github.com/NuxsGit/RAZKA/releases) · [Upstream VODKA](https://github.com/skuza-oss/vodka)

[![ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/P1P72AUTZV)
</div>

---

> [!WARNING]
> **Active development — current release: `v0.26.2+`.** RAZKA publishes tagged releases; see [Releases](https://github.com/NuxsGit/RAZKA/releases). AMD-specific work continues toward **90 FPS native at 1080p (Frame Generation OFF) on an AMD Radeon RX 9060 XT 16 GB (RDNA 4)**.

**RAZKA** (by **NuxsDev**) is an AMD Radeon-focused fork of **VODKA** (originally created by **skuza**, a standalone Windows x64 fork of `larp`), an Xbox Series compatibility layer that runs a title from a copy you supply.

> [!IMPORTANT]
> **This repository and its release ZIP contain no original game files, game code, game assets, saves, caches, or proprietary SDK binaries.** Supply your own copy of the Xbox Series title. The project is independent of the game's developer and publisher. The layer uses replacement HLSL written by hand or adapted from the layer's own shader translation output. See `shaders/replace/README.md` in the source tree.

---

## 🎯 Development Roadmap

RAZKA starts from VODKA's `v0.7.0` codebase and targets the following engineering milestones to unlock **90+ FPS native** on AMD RDNA 4 without Frame Generation:

- [ ] **Zero-Copy ReBAR (`GPU_UPLOAD` Heaps):** Use Direct3D 12 Agility SDK 1.620.2+ `D3D12_HEAP_TYPE_GPU_UPLOAD` when Smart Access Memory (Resizable BAR) is enabled to map dynamic buffers directly into CPU-visible VRAM, eliminating redundant RAM → Staging → VRAM copies.
- [ ] **Batched `GetWriteWatch` & Async Retirement:** Sort and merge dirty virtual memory ranges per reservation before kernel queries to cut CPU submission overhead, and offload expired D3D12 resource cleanup to a fence-driven background worker.
- [ ] **RDNA 4 (`Navi 44` / `Navi 48`) Shader Fast-Path:** Unlock full `FAST_FP` (`0x1f`) and native `FP16` (`f16native`) DXIL compilation on RX 9000 GPUs while keeping safe `FAST_FP` masks on RDNA 2/3.
- [ ] **Unlocked Hybrid Console Profile (`lockhart_unlocked`):** Combine Xbox Series S draw-call budgets with an uncapped frame rate and Series X texture/draw-distance quality to prevent CPU/driver draw-call bottlenecks.
- [ ] **Hybrid Quarter-Res DXR (`rt_mode = hybrid_quarter`):** Replace heavy local RT shadow passes on RDNA hardware with lightweight screen-space fallbacks and 1/4-resolution compute-denoised global illumination.
- [ ] **16 GB VRAM Texture Pool Scaling:** Raise `texheap` and mip retention ceilings up to **14.5 GB** on 16 GB cards (such as the RX 9060 XT) to prevent high-speed traversal streaming stutters.
- [x] **AMD FidelityFX™ First (FSR 4 / FSR 3.1):** Selectable FSR upscaling with runtime negotiation, plus optional frame generation.

---

## 💻 Requirements

- **Primary Development Target:** **AMD Radeon RDNA 4 (RX 9000 series, e.g. RX 9060 XT 16 GB)** with **Smart Access Memory (Resizable BAR) enabled in BIOS**.
- **Supported / Upstream Baseline:** **AMD Radeon RDNA 2 and RDNA 3 (RX 6000 / RX 7000)** (experimental upstream support) and **NVIDIA GeForce RTX** (upstream tested baseline). Intel graphics remain unverified.
- **Radeon Car Glass Shader Note:** On Radeon RX 6000 and 7000 cards, the launcher and game enable the car glass shader by default. If the driver crashes while preparing this shader, set `LARP_AMD_GLASS_PREPASS=0` before starting the launcher. The shader stays off by default on RX 9000 and unrecognized Radeon devices.
- **OS & CPU:** Windows 10 or 11 x64 and an `x86-64-v3` CPU with **AVX2** (AMD Ryzen 3000/5000/7000/9000 or Intel Haswell+). For experimental Linux support, see the [Linux guide](linux/README.md).
- **Graphics API:** Direct3D 12 GPU and driver with enhanced barriers, **Shader Model 6.6**, **Resource Binding Tier 3** for direct descriptor indexing, and support for **32-lane waves** (`Wave32`). Hardware ray tracing requires DXR. See [Direct3D 12 descriptor indexing requirements](https://microsoft.github.io/DirectX-Specs/d3d/HLSL_SM_6_6_DynamicResources.html#device-capability).
- **Runtimes:** On Windows, **Microsoft Direct3D 12 Agility SDK 1.620.2** beside the executable. The downloader also offers **FidelityFX (FSR)**, **DLSS**, **Streamline**, and **SDL3** for the features you use.

---

## 🚀 Quick Start

> [!NOTE]
> Tagged RAZKA builds (`v0.26.2+`) are published on the [Releases](https://github.com/NuxsGit/RAZKA/releases) page (`RAZKA-vX.Y.Z-Setup.exe` installer and `razka-vX.Y.Z-win64.zip` portable archive). To try unreleased work, build directly from source (see [Build from source](#build-from-source)).

- **Per-user installation:** Download `RAZKA-vX.Y.Z-Setup.exe` and `SHA256SUMS.txt` from the same release. Verify the hash with `Get-FileHash -Algorithm SHA256 .\RAZKA-vX.Y.Z-Setup.exe` before running it. Upgrading an existing **VODKA** install reuses its folder, settings, saves, runtimes and caches, and migrates shortcuts to `razka-launcher.exe`.
- **Portable installation:** Download `razka-vX.Y.Z-win64.zip` and `SHA256SUMS.txt`, verify the SHA-256 hash, and extract the archive into a writable folder **outside** your game directory, then run `razka-launcher.exe`. The archive also carries a byte-identical `vodka-launcher.exe` so older installs can self-update; the `vodka-win64.zip` release asset is the same ZIP under its pre-rebrand name.
- **Portable settings:** Create an empty file named `razka-portable.txt` next to the launcher executable before first launch to store settings locally (the legacy `vodka-portable.txt` marker is still honored). Existing saves and settings stay where they are.
- **Language:** New installations follow the Windows display language. Choose **Settings → Game & Paths → Launcher Language** to switch languages or return to **System Default** (the game manages its own text and subtitle language separately).
- **Controllers & DualSense:** With multiple controllers connected, **Auto** checks for duplicate input from remapping software (which can add ~16 ms delay on PlayStation buttons/triggers). If a PlayStation controller does not respond, install **SDL3** under **Runtimes** and select **SDL** under **Settings → Controls → DualSense Controller → PlayStation input**, then restart. Set `LARP_HIDE_PAD_CURSOR=1` if the mouse cursor remains visible while using a controller.

### GUI Launcher

1. Keep the launcher executable beside the runtime executable.
2. Open **Play**, select your game folder, and install the recommended AMD components (**D3D12**, **FidelityFX / FSR**, **SDL3**) under **Runtimes** (leave NVIDIA features off on Radeon GPUs).
3. Configure graphics options on **Play** and remap controls under **Settings → Controls** (or edit `bindings.ini` live during play).
4. To watch opening videos, turn off **Settings → Game & Paths → Skip Intro Movies** before launching.
5. **Version rollback:** Use **Settings → Game & Paths → Previous versions** to switch back to an eligible release from `v0.4.15` onward while preserving saves and caches.

*(If the launcher reports a missing Microsoft Edge WebView2 Runtime, install or repair the Evergreen Runtime. The command-line runtime works without WebView2.)*

### First-Person Camera

First-person FOV requires the supported `1.0.2.1` game executable. Open **Settings → Graphics → First-person FOV** or press **F10 → Picture** in-game to select **Default** or **70° to 120°** (base horizontal angle on 16:9). Press **F7** to toggle camera modes on supported builds.

### Linux Preview

Use a portable ZIP containing the `linux` directory and follow the [Linux guide](linux/README.md) to configure Proton with `umu` or a Wine prefix with `vkd3d-proton` (RADV driver recommended on AMD). Run `bash linux/setup.sh --install-compiler`, `bash linux/setup.sh --check`, and `bash linux/run.sh --config`.

### Command Line (PowerShell)

Download the Direct3D 12 runtime, AMD FidelityFX (FSR), and SDL3 with pinned SHA-256 verification, then launch the runtime:

```powershell
.\scripts\get-runtimes.ps1 -Components D3D12,FSR,SDL3
$env:LARP_FSR_PATH = Join-Path $PWD.Path 'fsr'
$env:LARP_RESOLUTION = '1920x1080'
$env:LARP_FRAME_RATE = '90'
.\razka.exe run 'F:\Games\Xbox Series Title\game_scarlett_master.exe' --execute --console series-s
```

Run `.\razka.exe config` to inspect active data and cache paths (defaults to `%LOCALAPPDATA%\larp\data` and `%LOCALAPPDATA%\larp\cache`, or local `data`/`cache` folders in portable mode; override with `LARP_DATA_DIR` and `LARP_CACHE_DIR`). The renamed `razka.exe` is the primary executable; `vodka.exe` remains supported as a compatibility alias when present.

---

## ⚙️ Upscaling & Frame Generation

On AMD Radeon GPUs, start with **AMD FSR** and leave NVIDIA features disabled:

```ini
upscaler = fsr
upscaler_mode = quality
frame_generator = off
frame_generation = off
```

| Setting | Options & Behavior |
| :--- | :--- |
| **`upscaler`** | Explicitly choose `fsr` (AMD; runtime uses FSR 4 on supported RDNA 4 hardware or FSR 3.1 otherwise), `off` (Game Default TAAU — renders `1280×720` internally at `1920×1080`), or `dlss` (NVIDIA RTX). FSR 4 uses the RDNA 4 WMMA / FP8 acceleration path; RDNA 3 uses the high-performance FP16 / DP4a profile with FSR 3.1. |
| **`upscaler_mode`** | `native` (`1920×1080`), `ultra quality`, `quality` (`1280×720`), `balanced`, `performance` (`960×544`), `ultra performance` *(rounded to 16-pixel tiles)* |
| **`frame_generator`** | `off` (lowest latency for native 90 FPS target), `fsr` (AMD FSR FG), `xess` (Intel XeSS FG — works on AMD & NVIDIA), `dlss` (RTX via [Universal MFG-Unlocker v1.7.3](https://github.com/dashdogy/MFG-Unlocker)) |
| **`frame_generation`** | `off`, or a multiplier from `2x` through `8x` (backend and GPU support determine the available ceiling). |

Press **F9** in-game to inspect live render and output resolutions. Resize the overlay from `75%` to `200%` under **Graphics** / **F10 → Picture** or via `LARP_PANEL_SCALE=125%`.

---

## 🛠️ PC Setup, Mods, Ultrawide & Controls

### PC Setup & Save Import
The launcher's **PC Setup** page checks Windows pagefile, shader cache profile, multi-GPU selection, Hardware-Accelerated GPU Scheduling (HAGS), driver version, game files, controller remappers, overlays, RAM/disk space, and VRAM pool tuning. Click **Apply all recommended** to apply fixes automatically, or import existing LarpCity saves with automatic backup.

### Mods & VISE
Open **Mods → Open folder** in the launcher and drop trusted `.dll` or `.asi` files into the `mods` directory (or configure `LARP_MODS_DIR` / `LARP_NO_MODS=1` via CLI). Close the game before toggling mods. **Native mods** and **VISE** (`vise-luau.asi`) are managed independently without conflicting.

### Ultrawide (`VI-Ultrawide`)
Enable **Ultrawide** in **Graphics** (or `LARP_ULTRAWIDE=1`) to run at native 21:9, 32:9, or custom aspect ratios with scaled HUD and loading art via built-in [VI-Ultrawide](https://github.com/outcome/VI-Ultrawide) (`crates/larp-ultrawide`). Custom parameters (`res_x`, `res_y`, `fov_scale`, `hud_scale`, `disable_upscaling`) live in `ultrawide\uw-options.ini`. Standard `3440×1440` and 16:10 presets apply UI fixes automatically.

### Native PC Keyboard & Mouse Controls
Includes 1:1 raw mouse aiming, per-seat vehicle/boat/aircraft bindings, native RAGE shortcuts (`H` headlights, `G` quick throw/detonate, `X` camera shoulder, `Ctrl` dive, `RMB` drive-by aim, scroll-wheel weapons), dynamic PC/PlayStation prompts, and a live **`F10 → Controls`** editor:

- **Movement & Actions:** `Shift` Run (assign to **Auto-Sprint Key** with **Tap A** under **Sprint Mode** for auto-tap) · `Space` Jump / Handbrake · `Ctrl` Crouch / Lean · `N` Horn · `Enter` Confirm.
- **Partial Trigger Pressure (Minigames / RPM Control):** Hold **U** (LT) or **O** (RT) starting at 50% pressure (add **Alt** for single-trigger or vehicle prompts):

| Hold Trigger | Decrease Pressure | Increase Pressure |
| :---: | :---: | :---: |
| **U** *(Left Trigger — LT)* | **7** | **8** |
| **O** *(Right Trigger — RT)* | **9** | **0** |

- **Aircraft Controls:** `W`/`S` Throttle · `Shift`/`Ctrl` Pitch (or configurable non-conflicting keys under **Vehicles & Aircraft**) · `Q`/`E` Yaw · `G` Landing Gear.
- **Live Hotkeys:** `F5` Force On-Foot · `F6` Cursor Lock · `F7` First-Person View · `F8` Vehicle Camera Auto-Center · `[` / `]` Aim Sensitivity · `F9` Performance HUD · `F10` Settings & Live Controls · `Alt+Enter` Borderless Fullscreen.

### Post-Processing & Screen Effects
Toggleable in **Settings → Graphics → Post-Processing & Screen Effects**, `settings.ini`, or **F10** (all default to **On**):

- **Motion Blur** (`motion_blur`)
- **Depth of Field** (`depth_of_field` / `LARP_DEPTH_OF_FIELD=0`) — *experimental*
- **Vignette** (`vignette` / `LARP_VIGNETTE=0`) — *experimental*
- **Aim & Speed Vignette** (`aim_vignette` / `LARP_AIM_VIGNETTE=0`) — *experimental, build 1.0.2.1*
- **Dark Screen Edges** (`dark_edges` / `LARP_DARK_EDGES=0`) — *experimental, partial*
- **Heat Haze** (`heat_haze` / `LARP_HEAT_HAZE=0`) — *experimental; skips heat shimmer while preserving sky/atmospheric scattering*

---

## 📊 Performance

### RAZKA Engineering Target (Work in Progress — Not Yet Achieved)

> [!NOTE]
> **No v1.0 benchmark is published yet.** The metrics below represent our target goals on an **AMD Radeon RX 9060 XT 16 GB (RDNA 4, ReBAR ON) + AMD Ryzen 7 5700X**, at **1920×1080 Native Rendering (Frame Generation OFF)**:

| Target Metric | Goal on RX 9060 XT 16 GB | Planned Mechanism |
| :--- | :---: | :--- |
| **Open-World Median FPS** | **90 FPS native** (`≤ 11.1 ms`) | ReBAR `GPU_UPLOAD` zero-copy + `lockhart_unlocked` draw budgets |
| **1% Low (p99 frametime)** | **75+ FPS** (`≤ 13.3 ms`) | Batched `GetWriteWatch` + 14.5 GB VRAM `texheap` + `prewarm_pso` |
| **CPU Frame Prep** | **`≤ 2.8 ms`** | Native CPU compilation (`target-cpu=native`, Fat LTO) + `frames_ahead = 2` |

<details>
<summary><strong>📈 Inherited Upstream VODKA Baseline Reference (<code>skuza/vodka</code> v0.3.0–v0.4.0)</strong></summary>

<br>

*Measured upstream on an **RTX 3070 8 GB + Ryzen 5 7600 (6C/12T)**, Xbox Series S preset, **1920×1080**, **DLSS Quality (Preset K)**, **Hardware Ray Tracing ON**, **Native / Frame Generation OFF**, 8 subrender workers, warm caches:*

| Benchmark | **VODKA v0.4.0** | LarpCity `v1.2.6-rc.2` (`06c7b857`) | Gain |
| :--- | ---: | ---: | ---: |
| **City — Median (120 s open world)** | **`30.4 fps`** (`33.0 ms`) | `25.4 fps` (`39.4 ms`) | **+19.7%** (`+5.0 fps` / `-6.4 ms`) |
| **City — Matched Draws (`8.4k–9.1k`)** | **`29.8 fps`** | `26.0 fps` | **+14.6%** (`+3.8 fps`) |
| **City — 1% Low (p99 frametime)** | **`23.4 fps`** (`42.8 ms`) | `20.4 fps` (`49.1 ms`) | **+14.7%** (`+3.0 fps`) |
| **City — CPU Frame Prep** | **`3.9 ms`** | `6.3 ms` | **-38.1%** (`-2.4 ms`) |
| **Prologue — Median (best of 2 `rc.2`)** | **`47.0 fps`** | `43.2 fps` | **+8.8%** (`+3.8 fps`) |
| **Prologue — 1% Low (p99 frametime)** | **`36.2 fps`** | `33.0 fps` | **+9.7%** (`+3.2 fps`) |
| **Prologue — Peak VRAM** | **`6,122 MB`** | `6,414 MB` | **-292 MB** |

Upstream VODKA Sprints 1–8 cut D3D12 command-list submissions from **152.5 to 78 lists/frame** and stripped >28,000 static DXIL instructions while keeping bit-exact unfused `SV_Position` invariance, alongside Fat LTO + PGO, `RAY_FLAG_SKIP_PROCEDURAL_PRIMITIVES`, lock-free descriptor hot paths, and `larp-shader` `meshexact` / `interphigh` / `f16native` passes.

</details>

### Offline Shader Prewarming

Pre-translate shaders into `LARP_CACHE_DIR\shaders` before launching (also available under **Settings → Advanced → Shader preparation** with **Full**, **Balanced**, and **Fast** modes):

```powershell
.\razka.exe prepare-shaders 'F:\Games\Xbox Series Title' --pipelines
```

---

## 🔍 Diagnosing Long Frames

- Enable **Settings → Advanced → GPU crash details** (or `LARP_D3D12_DRED=hw` on CLI) to capture hardware breadcrumbs on repeatable GPU crashes, then disable it afterward.
- Keep your shader cache across updates. Frame intervals `≥ 65 ms` are logged as `hitch: frame interval` with `copies_ms`, `copies_mb`, `copyback_ms`, and `copyback_mb`.

| Environment Variable | Effect |
| :--- | :--- |
| `LARP_AMD_GLASS_PREPASS=0` | Disable the Radeon RX 6000/7000 car glass shader prepass if driver compilation hangs. |
| `LARP_HITCH_MS=100` | Log frames of 100 ms or longer (`0` disables hitch reports). |
| `LARP_HOST_RAM_FLOOR_MB=768` | Skip new optional GPU copies when free system RAM drops below 768 MiB. |
| `LARP_THIN_PRIORITY=normal` | Restore default translator thread priority and Windows power policy. |
| `LARP_BG_ECORES=0` | Disable background efficiency-core placement on hybrid CPUs. |
| `LARP_IN_WORLD_PIPELINE_WORKERS=2` | Cap in-world pipeline worker threads after startup. |
| `LARP_LAZY_PIPELINES=1` | Skip full pipeline list replay at startup (leave off for smoothest first scene visits). |
| `LARP_PIPELINE_BANNER=startup` | Display compilation banner only during startup. |
| `LARP_KEEP_GRAPHICS_PIPELINES=base` | Retain extra base pipelines in RAM (`all` includes quad variants). |
| `LARP_RR_PREWARM_SR=0` | Skip early fallback upscaler creation on high-VRAM GPUs. |
| `LARP_DLSS_KEEP_SR=0` | Release Super Resolution while Ray Reconstruction is active to save VRAM. |
| `LARP_RDNA4_SHADER=auto\|on\|off` | Select the RDNA 4 shader profile. `auto` (default) requires a Navi 4x adapter plus D3D12 wave64, wave-op, native-FP16 and int64 support. It emits native FP16/FMA and packed 16-bit integer DXIL, and uses native integer DXIL forms instead of the RDNA 3 compiler workaround. `on` allows a compatible non-Navi adapter for diagnostics but still requires every capability; `off` restores the generic lowering. FP16 operations under round-toward-zero keep the exact fallback. Changing the mode automatically keys a separate shader cache. Set `LARP_PLAIN_INTS=1` to retain the integer workaround explicitly. |

Scheduling, pipeline retention, and long-frame diagnostics incorporate work from [recompdev/Tequila v0.1.0](https://github.com/recompdev/tequila/tree/b1bafc74a939a183e36f98b175cb277c15a50b1f) under the GNU GPL.

---

## 🛠️ Build from Source

### Prerequisites
- **Rust** toolchain via `rustup` (pinned in `rust-toolchain.toml`)
- **Visual Studio Build Tools** (C++ x64 workload + Windows SDK) & x64 **DirectX Shader Compiler (`dxc.exe`)** (`DXC` env var optional)
- **Node.js 24**, **pnpm 11**, **WebView2**, and **NSIS** (for launcher & Windows installer builds)

### Validation & Packaging

```powershell
.\scripts\check.ps1                   # Check runtime and launcher
.\scripts\check.ps1 -Scope Runtime    # Check runtime only
.\scripts\check.ps1 -Scope Launcher   # Check launcher only
.\scripts\build-release.ps1           # Build release ZIP & installer under dist\ (-SkipInstaller for portable)
```

### Native Local Build (RDNA 4 Tuning)

For a binary tuned to the exact CPU of the build machine, use the `release-native` profile (`opt-level = 3`, Fat LTO, one codegen unit and `panic = "abort"`) and set `RUSTFLAGS="-C target-cpu=native"`:

```powershell
$previousRustflags = $env:RUSTFLAGS
$env:RUSTFLAGS = "-C target-cpu=native"
try {
    cargo build --locked --profile release-native -p larp --target x86_64-pc-windows-msvc
} finally {
    $env:RUSTFLAGS = $previousRustflags
}
```

The executable is written under `target\x86_64-pc-windows-msvc\release-native\`. Keep `shader-replace` beside it as with other builds, or set `LARP_SHADER_REPLACE`. Do not use `scripts\build-release.ps1` for this variant: that script intentionally selects the portable `x86-64-v3` baseline. A `target-cpu=native` binary can use instructions unavailable on another PC and is intended for local benchmarking, not redistribution. Keep Cargo `target` directories separate between checkouts to avoid stale artifacts.

---

## 📜 License & Credits

RAZKA is licensed under **GPL-3.0-or-later**. Third-party source retains its upstream notices. Publish each binary release alongside equivalent access to the complete corresponding source for that exact build at no additional charge, including its build scripts, shader sources, and launcher sources when applicable. See [LICENSE](LICENSE) and [GPLv3 section 6](https://www.gnu.org/licenses/gpl-3.0.html#section6).

- **VODKA** (`skuza-oss/vodka`, `GPL-3.0-or-later`) — Direct upstream codebase, shader translation pipeline, launcher UI, and Sprint 1–8 / v0.7.0 optimizations by **skuza** and contributors.
- **VIctory** (`Marvisak/VIctory`) — Original Xbox Series compatibility layer by Marvisak and contributors.
- **XCL** (`ivall/xcl`) — Title behavior reference by ivall and contributors.
- **Darner** (`git.gtahub.st/TrustNo1/Darner`) — Mouse/keyboard bindings, 1:1 mouse look, map/menu hooks, and post-processing strips (`v2026.12.04.01`, originally via VIda and ZiZc3's VI-Patch).
- **larp (CNF build)** (`roystonfernz21/CNF-larp-GTA-6`) — Upstream source base for VODKA.
- **Community Enhanced larp** (`gamingwithhomie/larp`) — Save recovery, indirect-record validation, BC7 dictionary decoding, GPU buffer sync/readback, Chapter 1 hang fix, upload deduplication, VRAM/RT/query optimizations, and PR #591 screen-effect toggles.
- **VI-Ultrawide** (`outcome/VI-Ultrawide`) — Ultrawide and arbitrary aspect ratio support with scaled HUD (`v0.1.9`, `crates/larp-ultrawide`).
- **Universal MFG-Unlocker** (`dashdogy/MFG-Unlocker`) — On-demand native Streamline DLSS Frame Generation on RTX 20/30/40 GPUs.
- **OceanDrive** (`oceanport.site/SpaYco/OceanDrive`, `GPL-3.0`) — Async PSO compilation, slow PSO stall diagnostics, Series S native TAAU fallback, and automatic shader-heap profile setup.
- **Upstream `larpcity/larp`** (`GPL-3.0-or-later`) — CPU/GPU/DXR/shader/correctness improvements integrated across `v0.3.0`–`v0.4.0`.
- **GIMZZY** (`GimzzyLarpSrcV3.0.0`, `GPL-3.0-or-later`) — Audio crackling fix suite (MMCSS `"Pro Audio"`, MXCSR FTZ+DAZ, XMA/Opus buffer pooling), RAM/VRAM leak & settle-hitch fixes, GPU overlap/RT passes (`sendprep`, `placeline`, `cullfirst`), and `larp-shader` passes (`meshexact`, `interphigh`, `f16native`).
- **DropItLikeItsHot** (`RicerBoy/DropItLikeItsHot`), **MiniXS** (`Androtim/MiniXS`), & **Boxon** (`CaullenOmdahl/Boxon`, `GPL-3.0-or-later`) — `LARP_FILLED_LEVELS`, descriptor fixes, 64-way address-striped `watch.rs`, 4 KiB dirty tracking, hybrid `frame.rs` spin-sleep, and MMCSS `"Games"` worker boost.
