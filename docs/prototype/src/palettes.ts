import { ref, watchEffect } from 'vue'
import { dark, game } from './model'

type Trio = readonly [string, string, string]
interface Palette {
  id: string
  name: string
  dark: Trio
  light: Trio
}

const coast: Palette = {
  id: 'coast', name: 'Бирюза и медь',
  dark: ['#53d4be', '#87b7dc', '#f2a46e'],
  light: ['#007367', '#31658f', '#a54c16'],
}
export const palettes: Palette[] = [
  { id: 'blue', name: 'Синий',
    dark: ['#69adff', '#71d9ef', '#aed3ff'], light: ['#125ec1', '#006b82', '#355890'] },
  { id: 'green', name: 'Зелёный',
    dark: ['#6fd991', '#b4dc85', '#5ac6b0'], light: ['#16713a', '#4f6e12', '#006e5a'] },
  { id: 'orange', name: 'Оранжевый',
    dark: ['#ff995c', '#ffce80', '#f68774'], light: ['#aa4506', '#8a5500', '#a53a28'] },
  coast,
]

export const palette = ref(coast)
export const galleryBuild = document.body.dataset.start === 'palettes'
export const comparing = ref(galleryBuild)

// A scope gets the same semantic colors in a preview and in the full app.
export function colors(item: Palette, night: boolean, playing: boolean) {
  const tones = night ? item.dark : item.light
  const mixed = item.id === 'coast'
  const mode = mixed ? (playing ? 2 : 0) : (playing ? 0 : 1)
  const tail = mode === 0 ? 1 : 0
  return {
    '--primary': tones[0],
    '--secondary': tones[1],
    '--third': tones[2],
    '--mode': tones[mode],
    '--brand-tail': tones[tail],
    '--mode-bright': item.dark[mode],
    '--tail-bright': item.dark[tail],
  }
}

export function usePalette() {
  watchEffect(() => {
    const root = document.documentElement
    root.dataset.wlTheme = dark.value ? 'legato-dark' : 'legato'
    root.dataset.palette = palette.value.id
    for (const [name, value] of Object.entries(colors(palette.value, dark.value, game.value))) {
      root.style.setProperty(name, value)
    }
  })
}
