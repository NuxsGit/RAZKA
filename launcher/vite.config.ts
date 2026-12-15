import { defineConfig } from 'vite'

export default defineConfig({
  server: {
    host: '0.0.0.0',
    port: 1420,
    strictPort: true,
    // Arena proxies the preview under a per-sandbox e2b.app hostname.
    allowedHosts: true,
  },
})
