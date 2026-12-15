import { readFileSync } from 'node:fs'
import { defineConfig } from 'vite'

const { version } = JSON.parse(readFileSync(new URL('./package.json', import.meta.url), 'utf8'))

export default defineConfig({
  define: {
    __RAZKA_VERSION__: JSON.stringify(version),
  },
  server: {
    host: '0.0.0.0',
    port: 1420,
    strictPort: true,
    // Arena proxies the preview under a per-sandbox e2b.app hostname.
    allowedHosts: true,
  },
})
