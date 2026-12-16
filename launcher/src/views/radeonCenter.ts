import { icons } from '../controls'
import { t } from '../i18n'
import { radeonProfile, type RadeonProfile } from '../radeon'
import { resolveFsrSelection } from '../radeonProfiles'
import { vramReadout } from '../telemetryModel'
import type { Config, Hardware, RadeonGuide, Values, VideoMemory } from '../types'
import { esc, renderSwitch } from '../ui'

export interface RadeonCenterModel {
  config: Config
  values: Values
  hardware?: Hardware
  videoMemory?: VideoMemory | null
  profile: RadeonProfile
  nativeAvailable: boolean
  xessVerified: boolean
  telemetryPanel: string
}

const tx = (source: string, ...args: (string | number)[]) => esc(t(source, ...args))

export function adrenalinChecklist(guide: RadeonGuide): string {
  return [
    'RAZKA — Checklist AMD Software: Adrenalin Edition',
    `Anti-Lag 2: ${guide.antiLag2 ? 'On' : 'Off'}`,
    `Radeon Chill: ${guide.chill ? `On (${guide.chillMin}–${guide.chillMax} FPS)` : 'Off'}`,
    `Radeon Boost: ${guide.boost ? 'On' : 'Off'}`,
    'Note: checklist values are configured manually in Adrenalin; RAZKA does not write driver state.',
  ].join('\n')
}

function guideSwitch(key: keyof RadeonGuide, label: string, checked: boolean, description: string): string {
  return `<div class="radeon-guide-toggle">
    <div><strong>${tx(label)}</strong><p>${tx(description)}</p></div>
    ${renderSwitch('guide', key, label, checked)}
  </div>`
}

export function renderRadeonCenter(model: RadeonCenterModel): string {
  const { config, values, xessVerified } = model
  const profile = radeonProfile(model.hardware, config.launch.gpuProfile ?? 'auto')
  const guide = config.radeon
  const fsr = resolveFsrSelection(config.launch.fsrVersion ?? 'auto', profile)
  const memory = vramReadout(model.hardware, model.videoMemory)
  const totalGb = memory.totalBytes == null ? '—' : `${(memory.totalBytes / 1024 ** 3).toFixed(1)} GB`
  const arch = profile.isRdna4 ? 'RDNA 4 · GFX12' : profile.architecture === 'rdna3' ? 'RDNA 3 · GFX11' : 'AMD RADEON'
  const quality = values.upscaler_mode ?? 'default'
  const sharpener = values.upscaler_sharpener ?? 'default'
  const sharpeningSteps = ['off', '0.1', '0.2', '0.3', '0.4', '0.5', '0.6', '0.7', '0.8', '0.9', '1']
  const sharpeningValue = values.upscaler_sharpening ?? 'default'
  const sharpeningIndex = sharpeningValue === 'default' ? 2 : Math.max(0, sharpeningSteps.indexOf(sharpeningValue))
  const sharpeningLabel = sharpeningValue === 'default' ? 'Auto · 0.2' : sharpeningValue === 'off' ? t('Off') : sharpeningValue
  const fpsCap = values.frame_rate ?? 'default'
  const qualityModes = [
    ['native', 'Native AA', '100%'],
    ['ultra quality', 'Ultra Quality', '77%'],
    ['quality', 'Quality', '67%'],
    ['balanced', 'Balanced', '58%'],
    ['performance', 'Performance', '50%'],
  ] as const

  return `
    <div class="radeon-center-grid">
      <section class="bento-card radeon-identity-card">
        <div class="radeon-identity-mark" aria-hidden="true">R</div>
        <div class="radeon-identity-copy">
          <span class="card-kicker">${tx('Radeon Control Center')}</span>
          <h2>${esc(model.hardware?.gpu ?? t('AMD Radeon GPU'))}</h2>
          <p>${profile.isRdna4
            ? tx('Native RDNA 4 path: FSR 4 ML, WMMA matrix acceleration and FP16 / FP8 shader paths.')
            : profile.architecture === 'rdna3'
              ? tx('RDNA 3 path: FSR 3.1 FP16 / DP4a upscaling, asynchronous compute and Resizable BAR uploads.')
              : tx('FidelityFX and DirectX 12 controls with explicit hardware fallbacks.')}</p>
        </div>
        <div class="radeon-identity-facts">
          <span class="tech-badge crimson">${arch}</span>
          ${profile.chip ? `<span class="tech-badge">${profile.chip === 'navi48' ? 'NAVI 48' : 'NAVI 44'}</span>` : ''}
          <span class="tech-badge mono">VRAM ${totalGb}</span>
          <span class="tech-badge" title="${tx('Hardware capability only. Verify Above 4G Decoding and ReBAR in BIOS / Adrenalin.')}">${profile.rebarUpload ? 'ReBAR · ' + tx('Compatible') : 'ReBAR · N/D'}</span>
          <label class="tech-badge" for="gpu-profile-override">${tx('Hardware')}</label>
          <select id="gpu-profile-override" class="select-native" data-option="gpuProfile" aria-label="${tx('Hardware')}"${profile.isAmd ? '' : ' disabled'}>
            <option value="auto"${config.launch.gpuProfile !== 'rdna3' && config.launch.gpuProfile !== 'rdna4' ? ' selected' : ''}>${tx('Auto')}</option>
            <option value="rdna3"${config.launch.gpuProfile === 'rdna3' ? ' selected' : ''}>RDNA 3</option>
            <option value="rdna4"${config.launch.gpuProfile === 'rdna4' ? ' selected' : ''}>RDNA 4</option>
          </select>
        </div>
      </section>

      <div class="radeon-center-column">
      <section class="bento-card radeon-quality-card">
        <div class="bento-head"><div><span class="card-kicker">${tx('RAZKA runtime · settings.ini')}</span><h3>${tx('Image quality scale')}</h3></div><span class="tech-badge ${fsr.target === '4' ? 'crimson' : ''}" title="${tx('Requested provider target; the Console reports the loaded provider and any fallback')}">${esc(fsr.label)} · ${tx('target')}</span></div>
        <p class="card-description">${tx('Each stop changes the real internal render resolution. Native AA requires the Series X memory profile on FSR.')}</p>
        <div class="quality-gauge" role="radiogroup" aria-label="${tx('FSR quality mode')}">
          <div class="quality-line"><span style="width:${Math.max(0, qualityModes.findIndex(([id]) => id === quality) / (qualityModes.length - 1) * 100)}%"></span></div>
          ${qualityModes.map(([id, label, scale]) => {
            const disabled = id === 'native' && !model.nativeAvailable
            const selected = quality === id || (quality === 'default' && id === 'performance')
            return `<button type="button" role="radio" aria-checked="${selected}" class="quality-stop${selected ? ' is-active' : ''}" data-radeon-quality="${id}"${disabled ? ` disabled title="${tx('Native AA on FSR uses the Series X profile')}"` : ''}><i></i><strong>${tx(label)}</strong><small class="mono">${scale}</small></button>`
          }).join('')}
        </div>
        <div class="radeon-control-pair">
          <div class="radeon-control-block">
            <div class="control-label-row"><span>${tx('Sharpening filter')}</span><span class="tech-badge">${tx('Live')}</span></div>
            <div class="mini-segmented" role="radiogroup" aria-label="${tx('Sharpening filter')}">
              <button type="button" role="radio" aria-checked="${sharpener !== 'cas'}" class="${sharpener !== 'cas' ? 'is-active' : ''}" data-radeon-sharpener="rcas"><strong>RCAS</strong><small>${tx('Anti-ringing · recommended')}</small></button>
              <button type="button" role="radio" aria-checked="${sharpener === 'cas'}" class="${sharpener === 'cas' ? 'is-active' : ''}" data-radeon-sharpener="cas"><strong>CAS</strong><small>${tx('Micro-contrast')}</small></button>
            </div>
          </div>
          <div class="radeon-control-block">
            <div class="control-label-row"><label for="radeon-sharpening">${tx('Sharpening strength')}</label><output class="mono" id="slider-readout-upscaler_sharpening" for="radeon-sharpening">${esc(sharpeningLabel)}</output></div>
            <input type="range" id="radeon-sharpening" class="slider-input" data-slider="upscaler_sharpening" min="0" max="10" step="1" value="${sharpeningIndex}" style="--fill:${sharpeningIndex * 10}%" aria-valuetext="${esc(sharpeningLabel)}">
            <div class="range-labels"><span>0.0</span><span>RCAS / CAS</span><span>1.0</span></div>
          </div>
        </div>
      </section>

      <section class="bento-card radeon-driver-card">
        <div class="bento-head">
          <div><span class="card-kicker">${tx('Adrenalin checklist · manual driver step')}</span><h3>${tx('Low latency & power')}</h3></div>
          <button type="button" class="btn sm primary" data-action="open-radeon-software">${icons.spark}<span>${tx('Open Adrenalin')}</span></button>
        </div>
        <p class="driver-honesty">${icons.info}<span>${tx('AMD does not expose these per-game states to RAZKA. These controls save your checklist only; apply them in Adrenalin.')}</span></p>
        ${guideSwitch('antiLag2', 'AMD Anti-Lag 2', guide.antiLag2, 'Recommended with FG and high-FPS profiles. Reduces the CPU input queue in supported DX12 titles.')}
        ${guideSwitch('chill', 'Radeon Chill', guide.chill, 'Saves power between a minimum and maximum FPS target. Keep off for uncapped latency profiles.')}
        <div class="chill-range-grid${guide.chill ? '' : ' is-muted'}" id="chill-range-grid">
          <label><span>${tx('Chill minimum')}</span><span class="range-input-wrap"><input type="range" min="30" max="240" step="5" value="${guide.chillMin}" data-guide-range="chillMin" style="--fill:${(guide.chillMin - 30) / 210 * 100}%"><output class="mono" id="chill-min-output">${guide.chillMin} FPS</output></span></label>
          <label><span>${tx('Chill maximum')}</span><span class="range-input-wrap"><input type="range" min="35" max="300" step="5" value="${guide.chillMax}" data-guide-range="chillMax" style="--fill:${(guide.chillMax - 35) / 265 * 100}%"><output class="mono" id="chill-max-output">${guide.chillMax} FPS</output></span></label>
        </div>
        ${guideSwitch('boost', 'Radeon Boost', guide.boost, 'Dynamically lowers resolution during fast camera motion. Keep off with a fixed quality target.')}
        <button type="button" class="btn sm ghost checklist-copy" data-action="copy-adrenalin-checklist">${icons.copy}<span>${tx('Copy Adrenalin checklist')}</span></button>
      </section>

      </div>
      <div class="radeon-center-column">
      <section class="bento-card radeon-pipeline-card">
        <div class="bento-head"><div><span class="card-kicker">${tx('Frame pacing & shaders')}</span><h3>${tx('Cache and frame-rate cap')}</h3></div><span class="tech-badge">DX12</span></div>
        <div class="pipeline-row">
          <div><strong>${tx('Asynchronous shader cache')}</strong><p>${tx('Off precompiles pipelines before they are needed (fewer stutters). On loads faster but may compile lazily in new areas.')}</p></div>
          ${renderSwitch('option', 'lazyPipelines', 'Asynchronous shader cache', config.launch.lazyPipelines)}
        </div>
        <div class="pipeline-row">
          <div><strong>${tx('Frame-rate cap')}</strong><p>${tx('Off removes the engine cap. Lock 60 FPS for consistent pacing, or match your VRR display.')}</p></div>
          <div class="select-wrap compact-select"><select class="select-native" data-setting="frame_rate" aria-label="${tx('Frame-rate cap')}">
            ${[['default', t('Auto')], ['off', t('No limit')], ['30', '30 FPS'], ['60', '60 FPS'], ['75', '75 FPS'], ['90', '90 FPS'], ['120', '120 FPS'], ['144', '144 FPS'], ['165', '165 FPS'], ['240', '240 FPS']].map(([value, label]) => `<option value="${value}"${fpsCap === value ? ' selected' : ''}>${esc(label)}</option>`).join('')}
          </select><span class="select-chevron">${icons.chevron}</span></div>
        </div>
        <div class="pipeline-row">
          <div><strong>${tx('Async Compute Queue')}</strong><p>${tx('Uses RDNA asynchronous compute engines. Disable only when diagnosing a driver crash.')}</p></div>
          ${renderSwitch('option', 'asyncCompute', 'Async Compute Queue', config.launch.asyncCompute)}
        </div>
        <button type="button" class="btn sm radeon-prepare-button" data-process="shaders">${icons.shaders}<span>${tx('Prepare the full shader cache')}</span></button>
      </section>

      <section class="bento-card radeon-live-card">
        <div class="bento-head"><div><span class="card-kicker">${tx('Measured · never simulated')}</span><h3>${tx('Live FPS telemetry')}</h3></div><span class="tech-badge">P50 / P95 / P99</span></div>
        <div id="radeon-telemetry-body">${model.telemetryPanel}</div>
      </section>

      <section class="bento-card radeon-fallback-card">
        <div><span class="card-kicker">${tx('Compatibility fallback')}</span><h3>${tx('Intel XeSS fallback')}</h3><p>${xessVerified
          ? tx('Use only when diagnosing an FSR runtime issue. XeSS Super Resolution works on Radeon; XeSS FG is capped at 2× outside Intel Arc.')
          : tx('Intel XeSS is not verified on this installation. Install or repair it on the Runtimes page first: without libxess.dll the runtime stays on its fallback and XeSS never loads.')}</p></div>
        <div class="fallback-actions"><button type="button" class="btn sm" data-action="use-xess-fallback"${xessVerified ? '' : ` disabled title="${tx('Verify Intel XeSS in Runtimes first')}"`}>${tx('Use XeSS fallback')}</button><button type="button" class="btn sm ghost" data-action="restore-fsr">${tx('Restore FSR Auto')}</button></div>
      </section>
      </div>
    </div>`
}
