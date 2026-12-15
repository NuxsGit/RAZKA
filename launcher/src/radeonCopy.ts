import { t } from './i18n'

/** Radeon-first copy for shared settings whose legacy text named another vendor. */
export function radeonSettingDescription(key: string): string | undefined {
  switch (key) {
    case 'upscaler':
      return t('AMD FidelityFX Super Resolution 3.1 / 4 is tuned for Radeon, with FSR 4 ML on RDNA 4 and FSR 3.1 on older supported GPUs.')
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
