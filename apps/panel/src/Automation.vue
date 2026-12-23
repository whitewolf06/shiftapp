<script setup lang="ts">
import { FilePlus2, X } from '@lucide/vue'
import { WlButton, WlInput, WlSwitch } from 'legato-ui'
import { computed, ref, watch } from 'vue'
import { bridge } from './client'
import { busy, current, game, run } from './model'
import ProtectionSettings from './ProtectionSettings.vue'
import { append } from './rules'

const state = computed(() => current.value?.automation)
const paths = ref<string[]>([])
const enabled = ref(false)
const input = ref('')
const failure = ref('')
const choosing = ref(false)
const locked = computed(() => busy.value || game.value || choosing.value)
const saved = computed(() => JSON.stringify([state.value?.enabled, state.value?.paths]))
const changed = computed(() => saved.value !== JSON.stringify([enabled.value, paths.value]))
watch(saved, () => {
  paths.value = [...(state.value?.paths ?? [])]
  enabled.value = !!state.value?.enabled
}, { immediate: true })

async function add(pick: boolean) {
  failure.value = ''
  choosing.value = true
  try {
    const path = pick ? await bridge().core.invoke('panel', { request: { kind: 'pickgame' } }) : input.value
    if (typeof path === 'string') {
      paths.value = append(paths.value, path)
      input.value = ''
    }
  }
  catch (e) {
    failure.value = e instanceof Error ? e.message : String(e)
  }
  finally {
    choosing.value = false
  }
}

function remove(path: string) {
  paths.value = paths.value.filter(p => p !== path)
  if (!paths.value.length)
    enabled.value = false
}
</script>

<template>
  <p v-if="!state" class="muted">
    Для настроек автоматики обнови ShiftApp.
  </p>
  <div v-else class="automation">
    <ProtectionSettings v-if="current?.agents?.guard?.settings" :guard="current.agents.guard" />
    <section class="surface">
      <h2>Переключение режимов</h2>
      <p>Выбери файл самой игры. Когда запустится первая игра из списка, включим «Игру». После закрытия последней вернём «Работу». При смене окна режим сохранится.</p>
      <div class="row spread">
        <WlSwitch v-model="enabled" :disabled="locked || !paths.length">
          Переключать автоматически
        </WlSwitch>
        <strong>{{ state.owned ? 'Игра включена автоматически' : state.held ? 'Ручной выбор' : state.enabled ? 'Включено' : 'Выключено' }}</strong>
      </div>
      <p v-if="game">
        Настройки можно изменить в «Работе».
      </p>
      <div class="row add">
        <WlInput v-model="input" placeholder="Полный путь к .exe" aria-label="Путь к игре" :disabled="locked" @keydown.enter.prevent="!locked && add(false)" />
        <WlButton :disabled="locked || !input.trim()" @click="add(false)">
          Добавить
        </WlButton>
        <WlButton :disabled="locked" @click="add(true)">
          <template #icon>
            <FilePlus2 :size="16" />
          </template>
          Выбрать файл
        </WlButton>
      </div>
      <p v-if="failure" role="alert">
        {{ failure }}
      </p>
      <div v-for="path in paths" :key="path" class="row spread file">
        <div>
          <b>{{ path.split(/[\\/]/).at(-1) }}</b>
          <p>{{ path }}</p>
        </div>
        <button class="icon" :disabled="locked" :aria-label="`Убрать ${path}`" @click="remove(path)">
          <X :size="16" />
        </button>
      </div>
      <div class="row spread">
        <span class="muted">{{ paths.length }} из 32 · {{ changed ? 'Есть изменения' : 'Сохранено' }}</span>
        <WlButton variant="primary" :disabled="locked || !changed" @click="run({ kind: 'configure', rules: { enabled, paths: [...paths] } })">
          Сохранить правила
        </WlButton>
      </div>
      <p>Если вручную выбрать «Работу», автоматика подождёт закрытия игр. Включённую вручную «Игру» можно отключить в трее или горячей клавишей.</p>
      <WlButton v-if="state.held && !game" :disabled="busy" @click="run('resume')">
        Вернуть автоматическое переключение
      </WlButton>
    </section>
    <section class="surface">
      <WlSwitch :model-value="state.startup" :disabled="locked || state.isolated" @update:model-value="on => run({ kind: 'startup', on })">
        Запускать ShiftApp при входе в Windows
      </WlSwitch>
      <p>ShiftApp появится в трее. Перед переносом папки или удалением приложения выключи автозапуск.</p>
      <p v-if="state.warning" role="alert">
        {{ state.warning }}
      </p>
    </section>
  </div>
</template>

<style scoped>
.automation { display:grid; gap:16px; font-size:14px }
section { padding:20px 22px; min-width:0 }
p { line-height:1.5; color:var(--wl-text-2); margin:8px 0; font-size:13px; overflow-wrap:anywhere }
.row { margin:18px 0 0; gap:12px }
.add > :first-child { flex:1; min-width:0 }
strong { color:var(--mode); font-size:13px }
.file { border-bottom:1px solid var(--line); padding-bottom:6px }
.file div { min-width:0; overflow-wrap:anywhere }
.file button { flex:none }
[role=alert] { color:var(--amber) }
</style>
