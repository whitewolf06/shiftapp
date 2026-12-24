<script setup lang="ts">
import { WlButton } from 'legato-ui'
import { ref } from 'vue'
import { signal } from './client'

defineProps<{ needed: boolean }>()
const pending = ref(false)
const error = ref('')
async function allow() {
  pending.value = true
  error.value = ''
  try {
    await signal('capturefps')
  }
  catch {
    error.value = 'Сбор FPS не запущен. Остальная диагностика продолжается.'
  }
  finally {
    pending.value = false
  }
}
</script>

<template>
  <div v-if="needed" class="row spread permission">
    <div>
      <b>Для FPS нужно разрешение Windows</b>
      <p class="muted">
        Подтверди запуск shift-fps.exe. Он включит PresentMon до конца записи. Остальные показатели уже записываются.
      </p>
      <p v-if="error" role="alert">
        {{ error }}
      </p>
    </div>
    <WlButton size="sm" :disabled="pending" @click="allow">
      Разрешить FPS
    </WlButton>
  </div>
</template>

<style scoped>
.permission { margin-top:12px; padding-top:12px; gap:12px; border-top:1px solid var(--line); font-size:13px }
p { margin-top:4px }
[role=alert] { color:var(--amber) }
</style>
