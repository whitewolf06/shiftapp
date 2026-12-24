import { readFileSync } from 'node:fs'
import vue from '@vitejs/plugin-vue'
import { defineConfig } from 'vite'

export default defineConfig({
  base: './',
  plugins: [vue(), {
    name: 'panel-licenses',
    generateBundle() {
      const notices = [
        'legato-ui/LICENSE', 'legato-ui/fonts/gavia/OFL.txt', '@lucide/vue/LICENSE', 'vue/LICENSE',
      ].map(file => readFileSync(`node_modules/${  file}`, 'utf8'))
      this.emitFile({ type: 'asset', fileName: 'licenses.txt', source: notices.join('\n\n') })
    },
  }],
  build: { target: 'es2022', modulePreload: false },
})
