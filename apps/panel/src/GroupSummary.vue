<script setup lang="ts">
import { Box, Folder, Layers } from '@lucide/vue'
import { computed, shallowRef, watch } from 'vue'
import { iconMap } from './applications'
import { bridge } from './client'
import { current, game, navigate, policies, selected, watched } from './model'
import { processes } from './selection'

const rules = computed(() => current.value?.apps?.rules ?? [])
const icons = shallowRef(new Map<string, string>())
watch(() => rules.value.map(r => r.path).join('\n'), async (paths, _, cleanup) => {
  if (!paths)
    return
  let stale = false
  cleanup(() => { stale = true })
  try {
    const data = await bridge().core.invoke('panel', { request: { kind: 'appicons' } })
    if (!stale)
      icons.value = iconMap(data)
  }
  catch {
    // Initials are sufficient when Windows cannot provide icons.
  }
}, { immediate: true })

function name(path: string) {
  return path.split('\\').at(-1) || path
}
const sections = computed(() => {
  const node = policies.value?.node
  const docker = policies.value?.docker
  const items = current.value?.docker?.items ?? []
  const keep = 'Оставить в работе'
  const count = selected.value.length
  return [
    {
      tab: 'projects',
      title: node?.enabled ? 'Проекты · Все Node.js' : 'Проекты',
      note: node?.enabled ? `Снизить приоритет процессов Node.js. Исключений · ${node.except.length}`
        : count ? `Выбрано · ${processes(count)}. Приоритет будет снижен.` : '',
      empty: 'Выбери проекты или отдельные процессы.',
      rows: node?.enabled
        ? node.except.map(path => ({ path, label: name(path), action: keep }))
        : watched.value.map(path => ({ path, label: name(path), action: 'Следить за сборками и тестами' })),
    },
    {
      tab: 'apps', title: `Приложения · ${rules.value.length}`, note: '',
      empty: 'Добавь программу и выбери, как ограничить её в «Игре».',
      rows: rules.value.map(({ path, mode }) => ({ path, label: name(path), action: mode === 'eco' ? 'Эко' : 'Ниже обычного' })),
    },
    {
      tab: 'docker',
      title: docker?.enabled ? `Docker · Общая пауза · Исключения (${docker.except.length})` : `Docker · ${items.length}`,
      note: docker?.enabled && !docker.except.length ? 'Приостановить все работающие контейнеры.' : '',
      empty: 'Выбери контейнеры или включи общую паузу.',
      rows: docker?.enabled
        ? docker.except.map(path => ({ path, label: path, action: keep }))
        : items.map(i => ({ path: i.id, label: i.id.slice(0, 12), action: i.mode === 'pause' ? 'Пауза' : `${i.milli / 1000} CPU` })),
    },
  ] as const
})
</script>

<template>
  <div class="summary">
    <div class="surface intro row">
      <span class="symbol"><Layers :size="19" /></span>
      <div>
        <h3>{{ game ? 'Правила для «Игры»' : 'Что изменится в «Игре»' }}</h3>
        <p class="muted">
          В «Работе» ShiftApp вернёт прежние настройки и возобновит контейнеры, которые сам поставил на паузу.
        </p>
      </div>
    </div>
    <section v-for="part in sections" :key="part.tab" class="surface">
      <div class="row spread heading">
        <h3>{{ part.title }}</h3>
        <button class="link" :aria-label="`Настроить · ${part.title}`" @click="navigate(part.tab)">
          Настроить →
        </button>
      </div>
      <p v-if="part.note || !part.rows.length" class="note muted">
        {{ part.note || part.empty }}
      </p>
      <div v-for="row in part.rows" :key="row.path" class="entry row">
        <span v-if="part.tab === 'apps'" class="symbol app">
          <img v-if="icons.has(row.path)" :src="icons.get(row.path)" width="30" height="30" alt="">
          <span v-else>{{ row.label[0]?.toUpperCase() }}</span>
        </span>
        <span v-else class="symbol"><component :is="part.tab === 'docker' ? Box : Folder" :size="18" /></span>
        <div class="info" :title="row.path">
          <strong>{{ row.label }}</strong>
          <p v-if="part.tab !== 'docker'" class="muted">
            {{ row.path }}
          </p>
        </div>
        <span class="action">{{ row.action }}</span>
      </div>
    </section>
  </div>
</template>

<style scoped>
.summary { display:grid; gap:14px; grid-template-columns:minmax(0,1fr); font-size:13px }
.intro, .entry { padding:12px 19px; gap:14px }
.intro { padding-block:16px }
.intro p { margin-top:5px }
.symbol { display:grid; place-items:center; flex:none; width:37px; height:37px; border-radius:10px; color:var(--secondary); background:color-mix(in srgb,currentColor 10%,transparent) }
.intro .symbol { color:var(--mode) }
.heading { padding:12px 19px; background:var(--soft); border-radius:inherit }
.link { flex:none }
.entry, .note { position:relative; border-top:1px solid var(--line) }
.note { padding:12px 19px }
.entry::before { content:""; position:absolute; inset:13px auto 13px 0; width:4px; background:var(--mode); border-radius:0 4px 4px 0 }
.info { min-width:0 }
strong, .info p { display:block; overflow:hidden; white-space:nowrap; text-overflow:ellipsis }
strong { font-size:14px; font-weight:600 }
.info p { margin-top:3px; font-size:12px }
.app, .action { color:var(--disk); font-weight:550 }
.action { margin-left:auto; background:color-mix(in srgb,currentColor 10%,transparent); border-radius:8px; padding:6px 10px; flex:none; font-size:12px }
</style>
