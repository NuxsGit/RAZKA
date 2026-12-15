/** Fixed external destinations. The Tauri command validates the same keys. */
export const RAZKA_LINKS = {
  github: 'https://github.com/NuxsGit/RAZKA',
  issues: 'https://github.com/NuxsGit/RAZKA/issues',
  kofi: 'https://ko-fi.com/benuuk47',
  adrenalin: 'https://www.amd.com/en/products/software/adrenalin.html',
} as const

export type RazkaLink = keyof typeof RAZKA_LINKS
