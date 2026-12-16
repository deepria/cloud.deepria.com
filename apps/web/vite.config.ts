import vue from '@vitejs/plugin-vue'
import { defineConfig } from 'vite'
import { pwaBuild } from './pwa/build.ts'
import { fileURLToPath } from 'node:url'
const pwa = pwaBuild(fileURLToPath(new URL('.',import.meta.url)))

export default defineConfig({
  plugins: [vue(),pwa.plugin],
  define: { __APP_VERSION__: JSON.stringify(pwa.version) },
  server: {
    host: '127.0.0.1',
    strictPort: true,
    proxy: {
      '/api': process.env.CLOUD_API_PROXY ?? 'http://127.0.0.1:8080',
      '/uploads/': process.env.CLOUD_API_PROXY ?? 'http://127.0.0.1:8080',
    },
  },
})
