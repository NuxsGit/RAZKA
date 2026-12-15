import { t } from './i18n'

/** Radeon-first copy for shared settings whose legacy text named another vendor. */
export function radeonSettingDescription(key: string): string | undefined {
  switch (key) {
    case 'upscaler':
      return t('FSR 3.1 / 4 is tuned for Radeon. XeSS remains available as a compatibility fallback.')
    case 'upscaler_mode':
      return t('Native AA keeps every output pixel; Quality favours detail and Performance favours frame rate.')
    case 'frame_generation':
      return t('FSR Frame Generation inserts one interpolated frame (2×) between real rendered frames.')
    case 'upscaler_sharpener':
      return t('RCAS controls halos on the native FSR path. CAS adds a contrast-adaptive compute pass.')
    case 'frame_rate':
      return t('Choose a fixed cap for steady pacing, or Off to let your Radeon GPU run uncapped.')
    default:
      return undefined
  }
}
