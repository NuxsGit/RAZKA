import heroUrl from '../assets/radeon-frontier.png'
import { icons } from '../controls'
import { t } from '../i18n'
import {
  clampedFgValue,
  effectiveFgValue,
  FG_RATE_VALUES,
  fgRateToMultiplier,
  frameGenerationCap,
  type RadeonProfile,
  selectedFgGenerator,
} from '../radeon'
import {
  activeRadeonPreset,
  estimateDisplayLatency,
  RADEON_PRESET_IDS,
  radeonPreset,
  resolveFsrSelection,
} from '../radeonProfiles'
import { frameReadout, vramReadout } from '../telemetryModel'
import type {
  Config,
  Hardware,
  LiveTelemetry,
  ProcessStatus,
  Values,
  VideoMemory,
} from '../types'
import { esc } from '../ui'

export interface DashboardModel {
  config: Config
  values: Values
  hardware?: Hardware
  videoMemory?: VideoMemory | null
  telemetry: LiveTelemetry
  process?: ProcessStatus
  starting: boolean
  stopping: boolean
  profile: RadeonProfile
  runtimeStatus: { checked: boolean; verified: number; total: number }
  resolutionControl: string
  upscalerModeControl: string
  facts: string
  shaderDrawer: string
  shaderResult: string
}

const tx = (source: string, ...args: (string | number)[]) => esc(t(source, ...args))

function bytes(value: number | null): string {
  if (value == null || !Number.isFinite(value)) return '—'
  return `${(value / 1024 ** 3).toFixed(value >= 10 * 1024 ** 3 ? 1 : 2)} ${t('GB')}`
}

function gpuName(hardware: Hardware | undefined, profile: RadeonProfile): string {
  if (profile.model) return `AMD Radeon ${profile.model}`
  return (hardware?.gpu ?? t('AMD Radeon GPU')).replace(/\(TM\)|\(R\)/gi, '').replace(/\s+/g, ' ').trim()
}

function architectureLabel(profile: RadeonProfile): string {
  if (profile.architecture === 'rdna4') return 'RDNA 4 · GFX12'
  if (profile.architecture === 'rdna3') return 'RDNA 3 · GFX11'
  if (profile.architecture === 'rdna2') return 'RDNA 2'
  return profile.isAmd ? 'AMD RADEON' : 'GPU'
}

export function renderGpuTelemetry(model: DashboardModel): string {
  const running = !!model.process?.active && model.process.kind === 'play'
  const metrics = frameReadout(model.telemetry, running)
  const vram = vramReadout(model.hardware, model.videoMemory)
  const used = bytes(vram.usedBytes)
  const budget = bytes(vram.budgetBytes)
  const pct = vram.ratio == null ? 0 : Math.round(vram.ratio * 100)
  const elapsed = running && model.telemetry.startedAt
    ? Math.max(0, Date.now() - model.telemetry.startedAt)
    : 0
  const minutes = Math.floor(elapsed / 60000)
  const seconds = Math.floor(elapsed / 1000) % 60
  const session = `${String(minutes).padStart(2, '0')}:${String(seconds).padStart(2, '0')}`
  const unavailable = tx('Unavailable via DXGI')
  return `
    <div class="gpu-live-head">
      <div><span class="gpu-fps-value" id="gpu-fps">${metrics.fps == null ? '—' : metrics.fps.toFixed(0)}</span><span class="gpu-fps-unit">FPS</span></div>
      <span class="live-badge${running ? ' is-live' : ''}" id="gpu-live-badge"><span class="dot ${running ? 'live' : 'hollow'}"></span>${running ? tx('Live') : tx('Idle')} · <span class="mono" id="gpu-session">${session}</span></span>
    </div>
    <div class="gpu-metric-grid">
      <div class="gpu-metric"><span>${tx('1% Low')}</span><strong id="gpu-low">${metrics.onePercentLow == null ? '—' : metrics.onePercentLow.toFixed(0)}<small>${metrics.onePercentLow == null ? '' : ' FPS'}</small></strong></div>
      <div class="gpu-metric"><span>${tx('Frame time')}</span><strong id="gpu-frame-ms">${metrics.frameMs == null ? '—' : metrics.frameMs.toFixed(1)}<small>${metrics.frameMs == null ? '' : ` ${tx('ms')}`}</small></strong></div>
      <div class="gpu-metric is-unavailable" title="${unavailable}"><span>${tx('Temperature')}</span><strong>N/D<small>${tx('Adrenalin')}</small></strong></div>
      <div class="gpu-metric is-unavailable" title="${unavailable}"><span>${tx('GPU clock')}</span><strong>N/D<small>${tx('Adrenalin')}</small></strong></div>
    </div>
    <div class="vram-block">
      <div class="vram-label"><span>${tx('VRAM usage')}</span><strong class="mono" id="gpu-vram-text">${vram.usedBytes == null ? tx('Waiting for DXGI') : `${used} / ${budget}`}</strong></div>
      <div class="vram-track" role="progressbar" aria-label="${tx('VRAM budget used')}" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${pct}"><span id="gpu-vram-fill" style="width:${pct}%"></span></div>
      <div class="vram-foot"><span>${vram.totalBytes == null ? '' : `${tx('Dedicated')} ${bytes(vram.totalBytes)}`}</span><span id="gpu-sample-note">${metrics.sampleCount ? tx('1% Low ≈ P99 · {0} presents', metrics.sampleCount) : tx('Live counters start in game')}</span></div>
    </div>`
}

export function renderUpscalingLatency(model: DashboardModel): string {
  const running = !!model.process?.active && model.process.kind === 'play'
  const fg = fgRateToMultiplier(effectiveFgValue(model.values, model.hardware))
  const estimate = estimateDisplayLatency(running ? model.telemetry.frameMs : null, fg, model.values.frame_rate ?? 'default')
  return `<strong class="mono" id="latency-value">≈ ${estimate.milliseconds.toFixed(1)} <small>${tx('ms')}</small></strong>
    <span id="latency-note">${estimate.assumed ? tx('Estimate on a {0} FPS real-frame baseline', Math.round(estimate.baselineFps)) : tx('Estimate from live present pacing')}</span>`
}

export function renderDashboard(model: DashboardModel): string {
  const { config, values, profile } = model
  const running = !!model.process?.active && model.process.kind === 'play'
  const fsr = resolveFsrSelection(config.launch.fsrVersion ?? 'auto', profile)
  const active = activeRadeonPreset(config.launch, values, profile)
  const activePreset = active ? radeonPreset(active, profile) : null
  const currentFg = values.frame_generation ?? 'default'
  const shownFg = effectiveFgValue(values, model.hardware)
  const fgCap = frameGenerationCap(selectedFgGenerator(values), model.hardware)
  const fgLimitHint = fgCap.reason === 'xessNonIntel'
    ? tx('XeSS FG is capped at 2× outside Intel Arc')
    : tx('Not supported by the FSR FG backend')
  const resolution = config.launch.resolution === 'default'
    ? (config.launch.console === 'series-x' ? '3840×2160' : '1920×1080')
    : config.launch.resolution.replace('x', '×')
  const rt = model.runtimeStatus
  const runtimeLabel = !rt.checked
    ? t('Checking runtimes…')
    : rt.verified === rt.total && rt.total > 0
      ? t('{0}/{1} runtimes verified', rt.verified, rt.total)
      : t('{0}/{1} runtimes · action needed', rt.verified, rt.total)
  const xessSelected = values.upscaler === 'xess'
  const gameUpscaler = values.upscaler === 'off'
  const fsrExplanation = xessSelected
    ? t('XeSS compatibility mode is selected, not confirmed: the Console reports the provider actually loaded. If libxess.dll is missing, verify Intel XeSS in Runtimes or use Restore FSR Auto in the Radeon Control Center.')
    : gameUpscaler
      ? t('Game Default (TAAU) is selected. Choose an FSR target above to enable FidelityFX upscaling.')
      : profile.isRdna4
    ? t('Auto targets FSR 4 ML (WMMA / FP8) on this RDNA 4 GPU. If that provider is unavailable, the runtime reports its fallback to FSR 3.1.')
    : profile.architecture === 'rdna3'
      ? t('Auto targets FSR 3.1 with FP16 / DP4a on RDNA 3. Requesting FSR 4 falls back to FSR 3.1 because WMMA / FP8 requires RDNA 4.')
      : t('Auto lets FidelityFX choose for this GPU: FSR 4 on RDNA 4 or FSR 3.1 on RDNA 3. Explicit FSR 4 requests fall back to FSR 3.1 outside RDNA 4.')

  return `
    <div class="dashboard-grid">
      <section class="bento-card dashboard-hero" style="--hero-image:url('${heroUrl}')" aria-label="${tx('Play dashboard')}">
        <div class="hero-shade"></div>
        <div class="hero-content">
          <div class="hero-topline"><span class="tech-badge crimson">RED DEAD REDEMPTION</span><span class="tech-badge">${tx('Radeon optimized')}</span></div>
          <div class="hero-copy">
            <span class="hero-eyebrow">${running ? tx('Session in progress') : tx('Your frontier. Your frame rate.')}</span>
            <h2>${running ? tx('Ride on.') : tx('The West, unleashed.')}</h2>
            <p>${tx('Native RDNA paths, asynchronous shaders and FidelityFX — tuned without placebo toggles.')}</p>
          </div>
          <div class="hero-bottom">
            <div class="hero-actions">
              <button type="button" class="dashboard-play-button" id="topbar-launch" data-action="topbar-launch"${model.starting || model.stopping ? ' disabled' : ''}>
                ${running ? icons.stop : icons.play}<span>${running ? tx('Stop') : tx('PLAY')}</span>
              </button>
              <button type="button" class="hero-shader-button" data-process="shaders" title="${tx('Translate and cache shaders before play')}">${icons.shaders}<span>${tx('Prepare shaders')}</span></button>
            </div>
            <div class="hero-session-meta">
              <div><span>${tx('Active profile')}</span><strong>${esc(activePreset ? t(activePreset.shortName) : t('Custom'))}</strong></div>
              <div><span>${tx('Output')}</span><strong class="mono">${esc(resolution)}</strong></div>
              <button type="button" data-tab="Runtimes" class="hero-runtime-state"><span class="dot ${rt.checked && rt.verified === rt.total && rt.total > 0 ? 'ok' : 'warn'}"></span><span>${esc(runtimeLabel)}</span>${icons.arrowRight}</button>
            </div>
          </div>
        </div>
      </section>

      <section class="bento-card gpu-card" id="radeon-play-card" aria-label="${tx('Radeon GPU telemetry')}">
        <div class="bento-head">
          <div><span class="card-kicker">${tx('Graphics processor')}</span><h3>${esc(gpuName(model.hardware, profile))}</h3></div>
          <button type="button" class="tech-badge clickable" data-tab="Radeon">${architectureLabel(profile)} ${icons.arrowRight}</button>
        </div>
        <div id="gpu-telemetry-body">${renderGpuTelemetry(model)}</div>
      </section>

      <section class="bento-card fsr-card" aria-label="${tx('FSR upscaling and frame generation')}">
        <div class="bento-head">
          <div><span class="card-kicker">FIDELITYFX SUPER RESOLUTION</span><h3>${tx('Upscaling & Frame Generation')}</h3></div>
          <span class="tech-badge ${!xessSelected && !gameUpscaler && fsr.target === '4' ? 'crimson' : ''}" id="fsr-effective-badge" title="${tx('Requested provider target; the Console reports the loaded provider and any fallback')}">${xessSelected ? `XeSS · ${tx('target')}` : gameUpscaler ? 'TAAU' : `${fsr.fallback ? 'FSR 4 → 3.1' : esc(fsr.label)} · ${tx('target')}`}</span>
        </div>
        <div class="fsr-version-row" role="radiogroup" aria-label="${tx('FSR version')}">
          ${([
            ['auto', 'Auto', profile.isRdna4 ? 'FSR 4' : 'FSR 3.1'],
            ['3.1', 'FSR 3.1', 'FP16 / DP4a'],
            ['4', 'FSR 4', 'WMMA / FP8'],
          ] as const).map(([value, label, sub]) => `
            <button type="button" role="radio" aria-checked="${config.launch.fsrVersion === value}" class="fsr-version${config.launch.fsrVersion === value ? ' is-active' : ''}" data-fsr-version="${value}">
              <span>${label}</span><small>${sub}</small>
            </button>`).join('')}
        </div>
        <p class="fsr-explanation">${esc(fsrExplanation)}</p>
        <div class="fsr-controls-row">
          <label class="compact-field"><span>${tx('Resolution')}</span>${model.resolutionControl}</label>
          <label class="compact-field"><span>${tx('Render quality')}</span>${model.upscalerModeControl}</label>
        </div>
        <div class="fg-row">
          <div class="fg-label"><span>${tx('Frame Generation')}</span><small>${tx('FSR FG produces 1 interpolated frame (2×). Higher backend targets are shown but never faked.')}</small></div>
          <div class="fg-segmented" role="radiogroup" aria-label="${tx('Frame Generation multiplier')}">
            ${FG_RATE_VALUES.map(value => {
              const mult = fgRateToMultiplier(value)
              const selected = value === 'default' ? fgRateToMultiplier(shownFg) === 0 : shownFg === value
              const disabled = mult > fgCap.max
              const label = value === 'default' ? t('Off') : `${mult}×`
              return `<button type="button" role="radio" aria-checked="${selected}" data-fg-rate="${value}" class="${selected ? 'is-active' : ''}"${disabled ? ` disabled title="${fgLimitHint}"` : ''}>${esc(label)}</button>`
            }).join('')}
          </div>
        </div>
        <div class="latency-strip"><span>${tx('Estimated display latency')}</span><div id="upscaling-latency">${renderUpscalingLatency(model)}</div><button type="button" class="icon-button" data-tab="Radeon" title="${tx('Open Radeon Control Center')}" aria-label="${tx('Open Radeon Control Center')}">${icons.arrowRight}</button></div>
      </section>

      <section class="bento-card presets-card" aria-label="${tx('One-click Radeon profiles')}">
        <div class="bento-head"><div><span class="card-kicker">${tx('One-click tuning')}</span><h3>${tx('Radeon profiles')}</h3></div><span class="tech-badge">1 CLICK</span></div>
        <div class="radeon-preset-grid">
          ${RADEON_PRESET_IDS.map(id => {
            const preset = radeonPreset(id, profile)
            const selected = active === id
            return `<button type="button" class="radeon-preset${selected ? ' is-active' : ''}" data-action="apply-radeon-preset" data-radeon-preset="${id}" aria-pressed="${selected}">
              <span class="preset-check">${selected ? icons.check : ''}</span>
              <span class="preset-name">${tx(preset.name)}</span>
              <span class="preset-detail">${tx(preset.description)}</span>
              <span class="preset-tech mono">${esc(preset.badge)}</span>
            </button>`
          }).join('')}
        </div>
        <p class="preset-disclaimer">${icons.info}<span>${tx('Profiles write RAZKA settings immediately. Adrenalin items are added to your driver checklist, never reported as applied.')}</span></p>
      </section>

      <div class="dashboard-shader-slot">${model.shaderResult}${model.shaderDrawer}</div>
      <footer class="facts-bar dashboard-facts" id="play-facts">${model.facts}</footer>
    </div>`
}
