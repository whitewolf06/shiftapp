import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'

export default defineConfig({
  plugins: [vue()],
  define: { 'process.env.NODE_ENV': '"production"' },
  build: {
    outDir: '../../target/prototype/bundle',
    emptyOutDir: false,
    lib: { entry: 'src/main.ts', name: 'ShiftDemo', formats: ['iife'], fileName: () => 'app.js', cssFileName: 'app' },
  },
})
