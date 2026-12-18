<div align="center">

# RAZKA — AMD Radeon

**Experimental AMD Radeon (RDNA 2 / RDNA 3 / RDNA 4) Fork of [VODKA](https://github.com/skuza-oss/vodka)**

[![Status](https://img.shields.io/badge/Status-v0.26.x%20Active-ED1C24?style=for-the-badge)](#development-roadmap)
[![Target](https://img.shields.io/badge/Target-RX%209060%20XT%20%7C%2090%20FPS%20Series%20X-ED1C24?style=for-the-badge&logo=amd&logoColor=white)](#performance)
[![Direct3D 12](https://img.shields.io/badge/Direct3D%2012-Agility%20SDK%201.620.2-0078D4?style=for-the-badge)](#requirements)
[![License](https://img.shields.io/badge/License-GPL--3.0--or--later-blue?style=for-the-badge)](LICENSE)

[RAZKA GitHub](https://github.com/NuxsGit/RAZKA) · [Releases](https://github.com/NuxsGit/RAZKA/releases) · [Upstream VODKA](https://github.com/skuza-oss/vodka)

[![ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/P1P72AUTZV)
</div>

---

> [!WARNING]
> **Active development — current release: `v0.26.11+`.** RAZKA publishes tagged releases; see [Releases](https://github.com/NuxsGit/RAZKA/releases). Current open-world city baseline sits around **~50 FPS on the Xbox Series X profile**, with AMD-specific engineering focused on reaching **90 FPS native in the city on Series X (1080p, Frame Generation OFF) on an AMD Radeon RX 9060 XT 16 GB (RDNA 4)**.

**RAZKA** (by **NuxsDev**) is an AMD Radeon-focused fork of **VODKA** (originally created by **skuza**, a standalone Windows x64 fork of `larp`), an Xbox Series compatibility layer that runs a title from a copy you supply.

> [!IMPORTANT]
> **This repository and its release ZIP contain no original game files, game code, game assets, saves, caches, or proprietary SDK binaries.** Supply your own copy of the Xbox Series title. The project is independent of the game's developer and publisher. The layer uses replacement HLSL written by hand or adapted from the layer's own shader translation output. See `shaders/replace/README.md` in the source tree.

---

## 🎯 Development Roadmap

RAZKA starts from VODKA's `v0.7.0` codebase and targets the following engineering milestones to scale from the current **~40-50 FPS open-world city Series X baseline** up to **90 FPS native in the city on the Xbox Series X profile** (AMD RDNA 4, Frame Generation OFF):

- [ ] **Zero-Copy ReBAR (`GPU_UPLOAD` Heaps):** Use Direct3D 12 Agility SDK 1.620.2+ `D3D12_HEAP_TYPE_GPU_UPLOAD` when Smart Access Memory (Resizable BAR) is enabled to map dynamic buffers directly into CPU-visible VRAM, eliminating redundant RAM → Staging → VRAM copies.
- [ ] **Batched `GetWriteWatch` & Async Retirement:** Sort and merge dirty virtual memory ranges per reservation before kernel queries to cut CPU submission overhead in dense city draw-call bursts, and offload expired D3D12 resource cleanup to a fence-driven background worker.
- [ ] **RDNA 4 (`Navi 44` / `Navi 48`) Shader Fast-Path:** Unlock full `FAST_FP` (`0x1f`) and native `FP16` (`f16native`) DXIL compilation on RX 9000 GPUs while keeping safe `FAST_FP` masks on RDNA 2/3.
- [ ] **Series X City Draw-Call & Culling Optimization (`series-x`):** Keep full Xbox Series X assets, LODs, crowd/traffic density, and draw distance while batching command-list submissions and tightening frustum/occlusion culling (`cullfirst`, `sendprep`) to eliminate CPU/driver draw-call bottlenecks at 90 FPS.
- [ ] **Hybrid Quarter-Res DXR (`rt_mode = hybrid_quarter`):** Replace heavy local RT shadow passes on RDNA hardware with lightweight screen-space fallbacks and 1/4-resolution compute-denoised global illumination so Series X RT features stay viable at 90 FPS.
- [ ] **16 GB VRAM Texture Pool Scaling:** Validate full Series X texture-pool retention during high-speed city traversal on 16 GB cards (such as the RX 9060 XT) without stutters.
- [x] **Large-Card VRAM Headroom:** Bound the working budget to **14.5 GiB** on 16 GiB and larger cards before the normal target margin, leaving room for the driver, OS and DXGI while preserving the reported system budget.
- [x] **AMD FidelityFX™ First (FSR 4 / FSR 3.1):** Selectable FSR upscaling with runtime negotiation, plus optional frame generation.

---

## 💻 Requirements

- **Primary Development Target:** **AMD Radeon RDNA 4 (RX 9000 series, e.g. RX 9060 XT 16 GB)** with **Smart Access Memory (Resizable BAR) enabled in BIOS**.
- **Supported GPUs:** **AMD Radeon RDNA 2, RDNA 3 and RDNA 4 (RX 6000 / RX 7000 / RX 9000)** with at least **4 GiB of dedicated VRAM**. RAZKA is AMD-only: other GPU vendors and integrated/UMA adapters are refused at launch.
- **Radeon Car Glass Shader Note:** On Radeon RX 6000 and 7000 cards, the launcher and game enable the car glass shader by default. If the driver crashes while preparing this shader, set `LARP_AMD_GLASS_PREPASS=0` before starting the launcher. The shader stays off by default on RX 9000 and unrecognized Radeon devices.
- **OS & CPU:** Windows 10 or 11 x64 and an `x86-64-v3` CPU with **AVX2** (AMD Ryzen 3000/5000/7000/9000 or Intel Haswell+). For experimental Linux support, see the [Linux guide](linux/README.md).
- **Graphics API:** Direct3D 12 GPU and driver with enhanced barriers, **Shader Model 6.6**, **Resource Binding Tier 3** for direct descriptor indexing, and support for **32-lane waves** (`Wave32`). Hardware ray tracing requires DXR. See [Direct3D 12 descriptor indexing requirements](https://microsoft.github.io/DirectX-Specs/d3d/HLSL_SM_6_6_DynamicResources.html#device-capability).
- **Runtimes:** On Windows, **Microsoft Direct3D 12 Agility SDK 1.620.2** beside the executable. The downloader offers only **AMD FidelityFX (FSR upscaling and 2× frame generation)** and **SDL3** in addition to Agility SDK.

---

## 🚀 Quick Start

> [!NOTE]
> Tagged RAZKA builds (`v0.26.10+`) are published on the [Releases](https://github.com/NuxsGit/RAZKA/releases) page (`RAZKA-vX.Y.Z-Setup.exe` installer and `razka-vX.Y.Z-win64.zip` portable archive). To try unreleased work, build directly from source (see [Build from source](#build-from-source)).

- **Per-user installation:** Download `RAZKA-vX.Y.Z-Setup.exe` and `SHA256SUMS.txt` from the same release. Verify the hash with `Get-FileHash -Algorithm SHA256 .\RAZKA-vX.Y.Z-Setup.exe` before running it. Upgrading an existing **VODKA** install reuses its folder, settings, saves, runtimes and caches, and migrates shortcuts to `razka-launcher.exe`.
- **Portable installation:** Download `razka-vX.Y.Z-win64.zip` and `SHA256SUMS.txt`, verify the SHA-256 hash, and extract the archive into a writable folder **outside** your game directory, then run `razka-launcher.exe`. The archive also carries a byte-identical `vodka-launcher.exe` so older installs can self-update; the `vodka-win64.zip` release asset is the same ZIP under its pre-rebrand name.
- **Portable settings:** Create an empty file named `razka-portable.txt` next to the launcher executable before first launch to store settings locally (the legacy `vodka-portable.txt` marker is still honored). Existing saves and settings stay where they are.
- **Language:** New installations follow the Windows display language. Choose **Settings → Game & Paths → Launcher Language** to switch languages or return to **System Default** (the game manages its own text and subtitle language separately).
- **Controllers & DualSense:** With multiple controllers connected, **Auto** checks for duplicate input from remapping software (which can add ~16 ms delay on PlayStation buttons/triggers). If a PlayStation controller does not respond, install **SDL3** under **Runtimes** and select **SDL** under **Settings → Controls → DualSense Controller → PlayStation input**, then restart. Set `LARP_HIDE_PAD_CURSOR=1` if the mouse cursor remains visible while using a controller.

### Release downloads and security

- **Public download counts:** run `node scripts/release-stats.mjs` (Node.js 20+) to read GitHub's release-asset counts, separated by stable/prerelease and installer/portable. This does not add tracking to the launcher or collect personal data. Counts include repeated downloads and both ZIP aliases, omit deleted releases and Actions artifacts, and do not measure unique users or installations. GitHub may rate-limit unauthenticated requests.
- **VirusTotal:** the [provided analysis](https://www.virustotal.com/gui/file-analysis/NjNiM2RmNDRkYWQ2NmQxMmU1M2Y0MDc2MWQ4YTUxYWE6MTc5NzUzODExMQ==) is for SHA-256 `02900424510b21d9b957e2be32d8d8bffc9261510bec7d2e60a678bf91ab2158`, matching GitHub's digest for `RAZKA-v0.26.10-Setup.exe`. At the time inspected the page showed one suspicious detection and an ongoing analysis; results may change. This is a report for **that exact file**, not certification of other releases or a guarantee of safety. Compare the SHA-256 of the file you downloaded with the release's `SHA256SUMS.txt` and review the current report before running it. No file is uploaded automatically.

### GUI Launcher

1. Keep the launcher executable beside the runtime executable.
2. Open **Play**, select your game folder, and install the recommended AMD components (**D3D12**, **FidelityFX / FSR**, **SDL3**) under **Runtimes**.
3. Configure graphics options on **Play** and remap controls under **Settings → Controls** (or edit `bindings.ini` live during play).
4. To watch opening videos, turn off **Settings → Game & Paths → Skip Intro Movies** before launching.
5. **Version rollback:** Use **Settings → Game & Paths → Previous versions** to switch back to an eligible release from `v0.4.15` onward while preserving saves and caches.

*(If the launcher reports a missing Microsoft Edge WebView2 Runtime, install or repair the Evergreen Runtime. The command-line runtime works without WebView2.)*

### First-Person Camera

First-person FOV requires the supported `1.0.2.1` game executable. Open **Settings → Graphics → First-person FOV** or press **F10 → Picture** in-game to select **Default** or **70° to 120°** (base horizontal angle on 16:9). Press **F7** to toggle camera modes on supported builds.

### High-Refresh Displays (up to 240 FPS)

The launcher, `settings.ini`, **F10 → Picture**, and `LARP_FRAME_RATE` support frame-rate caps up to **240 FPS**. RAZKA reports the current Windows primary-display refresh rate to the game (capped at 240 Hz), so a 120/144/165/240 Hz desktop can unlock the matching console frame intervals instead of being limited by the old fixed 60 Hz mode. Values above 240 from `LARP_FRAME_RATE` are clamped to 240; runtime waits also enforce the 240 FPS ceiling.

With **FSR Frame Generation 2×**, pacing accounts for generated presentations: an uncapped or 240 FPS request uses at most 120 real frames plus 120 generated frames per second. Lower caps keep their real-frame rate (for example, 60 FPS real with 2× FG paces up to 120 presentations/s).

A 240 FPS option is a **ceiling, not a performance guarantee**. Actual presented FPS depends on the monitor mode, VSync/tearing, CPU/GPU headroom, and FSR Frame Generation. No RX 9060 XT / Ryzen 5700X measurement is implied.

### Experimental adaptive mip requests

Set `LARP_ADAPTIVE_MIP_LIMITS=1` before launching to allow texture-request eligibility to grow after two frames slower than the configured real-frame interval (up to 4×). It returns to native limits as soon as pacing recovers or pauses, the frame interval changes, or VRAM / Windows commit / physical RAM pressure is detected. The option is **off by default**, requires a supported game build with a verified eligibility hook, and does not change the frame-rate ceiling.

### Linux Preview

Use a portable ZIP containing the `linux` directory and follow the [Linux guide](linux/README.md) to configure Proton with `umu` or a Wine prefix with `vkd3d-proton` (RADV driver recommended on AMD). Run `bash linux/setup.sh --install-compiler`, `bash linux/setup.sh --check`, and `bash linux/run.sh --config`.

### Command Line (PowerShell)

Download the Direct3D 12 runtime, AMD FidelityFX (FSR), and SDL3 with pinned SHA-256 verification, then launch the runtime with the **Xbox Series X** console profile:

```powershell
.\scripts\get-runtimes.ps1 -Components D3D12,FSR,SDL3
$env:LARP_FSR_PATH = Join-Path $PWD.Path 'fsr'
$env:LARP_RESOLUTION = '1920x1080'
$env:LARP_FRAME_RATE = '90'
.\vodka.exe run 'F:\Games\Xbox Series Title\game_scarlett_master.exe' --execute --console series-x
