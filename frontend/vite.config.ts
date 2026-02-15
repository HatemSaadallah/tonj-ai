import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'

const apiTarget = process.env.VITE_API_TARGET || 'http://localhost:3000'
const wsTarget = process.env.VITE_WS_TARGET || 'ws://localhost:3000'

export default defineConfig({
  plugins: [react()],
  server: {
    host: '0.0.0.0',
    proxy: {
      '/api': apiTarget,
      '/ws': { target: wsTarget, ws: true },
      '/healthz': apiTarget,
    },
  },
})
