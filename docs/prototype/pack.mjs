import { readFileSync, writeFileSync } from 'node:fs'

const root = '../../target/prototype/'
const read = file => readFileSync(file, 'utf8')
const css = read(root + 'bundle/app.css')
const script = read(root + 'bundle/app.js').replace(/<\/script/gi, '<\\/script')
const licenses = [
  'legato-ui/LICENSE', 'legato-ui/fonts/gavia/OFL.txt', '@lucide/vue/LICENSE', 'vue/LICENSE',
].map(file => read('node_modules/' + file)).join('\n\n')
for (const start of ['overview', 'palettes']) {
  const name = start === 'palettes' ? 'Palettes' : 'ShiftApp'
  writeFileSync(root + name + '.html', `<!doctype html>
<html lang="ru" data-wl-theme="legato-dark"><head>
<meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; font-src data:; img-src data:">
<title>ShiftApp · Прототип</title>
<style>${css}</style></head><body data-start="${start}">
<div id="app"></div><script>${script}</script>
<!-- ${licenses.replaceAll('-->', '—>')} -->
</body></html>`)
}
