import { readFileSync } from 'node:fs'
import { defineConfig } from 'vite'
import { fileURLToPath } from 'node:url'

const { version } = JSON.parse(readFileSync(new URL('./package.json', import.meta.url), 'utf8'))

export default defineConfig({
  define: {
    __RAZKA_VERSION__: JSON.stringify(version),
  },
  build: {
    rollupOptions: {
      input: { main: fileURLToPath(new URL('./index.html', import.meta.url)), splashscreen: fileURLToPath(new URL('./splashscreen.html', import.meta.url)) },
    },
  },
  server: {
    host: '0.0.0.0',
    port: 1420,
    strictPort: true,
    // Arena proxies the preview under a per-sandbox e2b.app hostname.
    allowedHosts: true,
  },
})
