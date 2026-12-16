import { invoke } from '@tauri-apps/api/core'
import { runSplashTransition } from './splashFlow'

// Rust has an independent timeout if either webview fails before this completes.
void runSplashTransition({
  reducedMotion: window.matchMedia('(prefers-reduced-motion: reduce)').matches,
  wait: ms => new Promise(resolve => setTimeout(resolve, ms)),
  isMainReady: () => invoke<boolean>('splash_can_close'),
  startExit: () => document.getElementById('stage')?.classList.add('is-exiting'),
  close: () => invoke('close_splashscreen'),
}).catch(error => console.error('Splash screen:', error))
