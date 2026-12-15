<script setup lang="ts">
import { ref, computed } from 'vue'
import { WlButton, WlCheckbox, WlInput, WlSegmented } from 'legato-ui'
import { Check, ChevronRight, Clock3, LockKeyhole, Search, Terminal, Info, Undo2 } from '@lucide/vue'
import { amount, changed, count, draft, folder, game, memory, navigate, opened, processes,
  projects, selected, setMode, sum, type Project } from './model'
import Mark from './Mark.vue'

const query = ref('')
const filter = ref('all')
const options = [{ value: 'all', label: 'Все проекты' }, { value: 'group', label: 'В группе' }]
const rows = computed(() => projects.value.filter(p => {
  const q = query.value.toLowerCase().trim()
  return (filter.value === 'all' || count(selected.value, p) > 0)
    && [folder(p), ...p.jobs.map(j => [j.name, j.pid, j.port].join(' '))].join(' ').toLowerCase().includes(q)
}))
const expanded = (p: Project) => opened.value === p.name || Boolean(query.value.trim())
const projectCount = computed(() => projects.value.filter(p => count(draft.value, p)).length)
function mark(ids: number[], checked: boolean) {
  if (game.value) return
  const keep = draft.value.filter(id => !ids.includes(id))
  draft.value = checked ? [...keep, ...ids] : keep
}
function apply() {
  if (game.value) return
  selected.value = [...draft.value]
  navigate('overview')
}
</script>

<template>
  <div class="manager">
    <div class="row context">
      <LockKeyhole v-if="game" :size="16"/><Info v-else :size="16"/>
      {{ game ? 'Чтобы изменить группу, вернись в рабочий режим.'
        : 'В игровом режиме ShiftApp снизит приоритет только отмеченных процессов.' }}
    </div>
    <div class="row spread toolbar">
      <WlInput v-model="query" placeholder="Поиск по проекту, PID или порту" aria-label="Поиск по проектам" clearable>
        <template #prefix><Search :size="16"/></template>
      </WlInput>
      <WlSegmented :options="options" aria-label="Показать проекты" :model-value="filter"
        @update:model-value="v => filter = v || 'all'"/>
    </div>
    <div class="surface listing">
      <div class="grid header">
        <span>Проект и процесс</span><span>PID</span><span>Порт</span><span>CPU</span>
        <span>В ОЗУ</span><span>Выделено</span>
      </div>
      <section v-for="p in rows" :key="p.name" :class="{ expanded: expanded(p) }">
        <div class="grid parent">
          <div class="row identity">
            <WlCheckbox :model-value="count(draft,p) === p.jobs.length" :disabled="game"
              :indeterminate="count(draft,p) > 0 && count(draft,p) < p.jobs.length"
              :aria-label="'Выбрать ' + p.name" @update:model-value="v => mark(p.jobs.map(j => j.pid),v)"/>
            <button class="row expand" :aria-expanded="expanded(p)" :disabled="!!query.trim()"
              @click="opened = expanded(p) ? '' : p.name">
              <ChevronRight class="arrow" :size="16"/>
              <Mark :project="p"/>
              <span class="text">
                <span class="row name">{{ p.name }}<small>{{ count(draft,p) }} из {{ p.jobs.length }}</small></span>
                <span class="path" :title="folder(p)">{{ folder(p) }}</span>
              </span>
            </button>
          </div>
          <span/><span/><span>{{ amount(sum(p,'cpu')) }}%</span>
          <span>{{ memory(sum(p,'ram')) }}</span><span>{{ memory(sum(p,'allocated')) }}</span>
        </div>
        <template v-if="expanded(p)">
          <div v-for="j in p.jobs" :key="j.pid" class="grid child">
            <div class="row">
              <span class="branch"/>
              <WlCheckbox :model-value="draft.includes(j.pid)" :disabled="game"
                :aria-label="'Выбрать PID ' + j.pid" @update:model-value="v => mark([j.pid], v)"/>
              <Terminal :size="15"/>{{ j.name }}
              <button v-if="j.age" title="Проверить забытые серверы" aria-label="Проверить сервер"
                @click="navigate('review')"><Clock3 :size="15"/></button>
            </div>
            <span>{{ j.pid }}</span>
            <span>{{ j.port ?? '—' }}</span><span>{{ amount(j.cpu) }}%</span>
            <span>{{ memory(j.ram) }}</span><span :class="{ warning: j.age }">{{ memory(j.allocated) }}</span>
          </div>
        </template>
      </section>
      <div v-if="!rows.length" class="empty">Проектов с такими параметрами нет</div>
    </div>
    <footer class="row spread">
      <div class="row total">
        <span>{{ projectCount }} из {{ projects.length }} проектов</span>
        <span class="muted">·</span><span>{{ processes(draft.length) }}</span>
      </div>
      <WlButton v-if="game" variant="primary" @click="setMode(false)">Вернуться к работе</WlButton>
      <div v-else class="row">
        <WlButton v-if="changed" variant="ghost" @click="draft = [...selected]">
          <template #icon><Undo2 :size="16"/></template>Отмена
        </WlButton>
        <WlButton v-else variant="ghost" :disabled="!draft.length" @click="draft = []">Сбросить</WlButton>
        <WlButton variant="primary" @click="apply">
          <template #icon><Check :size="16"/></template>Применить выбор
        </WlButton>
      </div>
    </footer>
  </div>
</template>

<style scoped>
.manager { min-height:100%; display:flex; flex-direction:column }
.context { font-size:13.5px; color:var(--wl-text-2) }
.context svg { color:var(--wl-text-accent) }
.toolbar { margin:21px 0 17px; gap:15px }
.toolbar > :first-child { width:min(355px,55%) }
.listing { overflow:auto }
.grid { display:grid; grid-template-columns:minmax(260px, 1fr) 64px 57px 66px 90px 92px;
  padding:0 18px; column-gap:14px; align-items:center; min-width:735px; text-align:right }
.grid>:first-child { text-align:left }
.header { height:37px; background:var(--wl-bg-soft); font-size:12px; color:var(--wl-text-2) }
.header span:first-child { padding-left:1px }
.parent { height:66px; font-size:13px; border-top:1px solid var(--line); font-weight:500 }
.expanded .parent { background:color-mix(in srgb,var(--wl-accent-soft) 52%,var(--wl-bg-raised)) }
.parent:hover { background:var(--wl-bg-hover) }
.identity { gap:9px }
.expand,.expand:disabled { text-align:left; flex:1; gap:10px; padding:5px 0; opacity:1 }
.arrow { color:var(--wl-text-3) }
.expanded .arrow { transform:rotate(90deg); color:var(--wl-text-accent) }
.text { overflow:hidden }
.name { font-size:14px; font-weight:600 }
small { font-size:11px; font-weight:500; white-space:nowrap; color:var(--wl-text-3) }
.path { display:block; margin-top:3px; color:var(--wl-text-3); font-size:11.5px; font-weight:400;
  overflow:hidden; text-overflow:ellipsis; white-space:nowrap }
.child { height:42px; background:var(--soft); border-top:1px solid var(--line); font-size:13px; color:var(--wl-text-2) }
.child>.row { padding-left:23px; gap:10px }
.child button, .warning { color:var(--amber) }
.branch { width:16px; height:21px; margin-top:-21px; border:solid var(--wl-border); border-width:0 0 1px 1px; border-radius:0 0 0 4px }
footer { margin-top:auto; padding-top:20px; flex-wrap:wrap }
.total { font-weight:500; font-size:13px }
@media (max-width:800px) {
  .toolbar { flex-wrap:wrap }
  .toolbar > :first-child { width:100% }
  .listing { min-height:150px }
}
</style>
