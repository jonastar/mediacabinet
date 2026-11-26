import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

// The Rust server listens on 8420 by default (CABINET_BIND). CABINET_DEV_SERVER is
// another one, such as the test server's http://127.0.0.1:8521.
const server = process.env.CABINET_DEV_SERVER ?? 'http://127.0.0.1:8420'

export default defineConfig({
  plugins: [react()],
  // hls.js is its own chunk, loaded only when a stream needs it.
  build: { chunkSizeWarningLimit: 600 },
  server: {
    proxy: {
      '/api': server,
      // The TV app (players/web), which the server hosts from its build.
      '/tv-mode': server,
    },
  },
})
