/** Delay the transition until both the animation and main-window startup finish. */
export async function runSplashTransition(options: {
  reducedMotion: boolean
  wait: (ms: number) => Promise<unknown>
  isMainReady: () => Promise<boolean>
  startExit: () => void
  close: () => Promise<unknown>
}): Promise<void> {
  await options.wait(options.reducedMotion ? 100 : 3600)
  while (!(await options.isMainReady())) await options.wait(100)
  options.startExit()
  await options.wait(options.reducedMotion ? 0 : 450)
  await options.close()
}
