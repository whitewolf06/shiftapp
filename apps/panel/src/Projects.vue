<script setup lang="ts">
import type { Project } from './client'
import { Check, ChevronRight, Info, LockKeyhole, Search, Terminal, Undo2 } from '@lucide/vue'
import { WlButton, WlCheckbox, WlInput, WlSegmented } from 'legato-ui'
import { computed, nextTick, ref, watch } from 'vue'
import Empty from './Empty.vue'
import GameRule from './GameRule.vue'
import Mark from './Mark.vue'
import { busy, changed, checked, chosen, draft, dropMissing, except, game, inventoryError, locked, mark, missing,
  opened, policies, projects, reset, roots, run, watched } from './model'
import Refresh from './Refresh.vue'
import { id, memory, percent, processes, root } from './selection'

const rule = computed(() => policies.value?.node)
const auto = computed(() => rule.value?.enabled)
const nodeCount = (p: Project) => p.members.filter(j => j.name.toLowerCase() === 'node.exe').length
const query = ref('')
const filter = ref('all')
const options = [{ value: 'all', label: 'Все проекты' }, { value: 'group', label: 'В группе' }]
const rows = computed(() => projects.value.filter(p => {
  const q = query.value.toLowerCase().trim()
  return (auto.value || filter.value === 'all' || p.members.some(chosen.value) || watched.value.includes(root(p)))
    && [p.name, p.root, ...p.members.map(j => [j.name, j.pid, ...j.ports].join(' '))].join(' ').toLowerCase().includes(q)
}))
const expanded = (p: Project) => opened.value === root(p) || Boolean(query.value.trim())
const projectCount = computed(() => projects.value.filter(p => p.members.some(checked.value)).length)
const eligible = (p: Project) => p.members.filter(m => m.eligible)
const all = (p: Project) => roots.value.includes(root(p))

watch(opened, async focus => {
  if (focus === null)
    return
  filter.value = 'all'
  if (focus.startsWith('search:')) {
    query.value = focus.slice(7)
    return
  }
  query.value = ''
  await nextTick()
  document.querySelector('.expanded')?.scrollIntoView({ block: 'nearest' })
}, { immediate: true })
</script>

<template>
  <div class="manager">
    <GameRule scope="node" />
    <div v-if="auto" class="row context">
      <Info :size="16" />
      {{ game ? 'Чтобы изменить исключения, вернись в «Работу».' : 'Отметь проекты, где Node.js должен сохранить обычный приоритет. Выбор сохранится сразу.' }}
    </div>
    <div v-else class="row context">
      <LockKeyhole v-if="game" :size="16" /><Info v-else :size="16" />
      {{ game ? roots.length ? 'Следим за новыми сборками и тестами. Менять выбор можно в «Работе».' : 'Чтобы изменить группу, вернись в «Работу».'
        : 'Целые проекты сохраним для следующих запусков. Отдельные процессы действуют только в текущем сеансе.' }}
    </div>
    <div class="row spread toolbar">
      <WlInput v-model="query" placeholder="Поиск по проекту, PID или порту" aria-label="Поиск по проектам" clearable>
        <template #prefix>
          <Search :size="16" />
        </template>
      </WlInput>
      <WlSegmented
        v-if="!auto"
        :options="options" aria-label="Показать проекты" :model-value="filter"
        @update:model-value="v => filter = v || 'all'"
      />
      <Refresh />
    </div>
    <div class="surface listing">
      <div class="grid header">
        <span>Проект и процесс</span><span>PID</span><span>Порт</span><span>CPU</span>
        <span>В ОЗУ</span><span>Выделено</span>
      </div>
      <Empty v-if="inventoryError || !projects.length" />
      <div v-else-if="!rows.length" class="empty">
        Проектов с такими параметрами нет
      </div>
      <section v-for="p in inventoryError ? [] : rows" :key="root(p)" :class="{ expanded: expanded(p) }">
        <div class="grid parent">
          <div class="row identity">
            <WlCheckbox
              v-if="auto" :model-value="rule?.except.includes(root(p))" :disabled="locked || !p.root"
              :aria-label="`Исключить ${root(p)}`" @update:model-value="v => p.root && except('node', p.root, v)"
            />
            <div v-else :title="!p.root ? 'Без проекта можно выбирать только отдельные процессы' : 'Весь проект, включая новые сборки и тесты'">
              <WlCheckbox
                :model-value="all(p)" :disabled="locked || !p.root || !eligible(p).length"
                :indeterminate="p.members.some(checked) && !all(p)"
                :aria-label="`Выбрать ${p.name}`" @update:model-value="v => p.root && mark(p, v)"
              />
            </div>
            <button
              class="row expand" :aria-expanded="expanded(p)" :disabled="!!query.trim()"
              :data-testid="`expand-${p.members[0]?.pid}`" @click="opened = expanded(p) ? null : root(p)"
            >
              <ChevronRight class="arrow" :size="16" />
              <Mark :project="p" />
              <span class="text">
                <span class="row name"><span>{{ p.name }}</span><small v-if="auto" class="auto">{{ !p.root ? 'Без изменений' : rule?.except.includes(root(p)) ? 'Исключение' : `Node.js · ${nodeCount(p)}` }}</small>
                  <small v-else>{{ p.members.filter(checked).length }} из {{ p.members.length }}</small>
                  <small v-if="!auto && all(p)" class="auto" title="Включая новые сборки и тесты">Авто</small></span>
                <span class="path" :title="p.root ?? ''">{{ p.root ?? (auto ? 'Папка проекта неизвестна' : 'Выбери процессы по одному') }}</span>
              </span>
            </button>
          </div>
          <span /><span /><span>{{ percent(p.cpu_percent) }}</span>
          <span>{{ memory(p.working_set) }}</span><span>{{ memory(p.private_bytes) }}</span>
        </div>
        <template v-if="expanded(p)">
          <div v-for="j in p.members" :key="id(j)" class="grid child">
            <div class="row" :title="!j.eligible && !game ? 'Приоритет уже понижен' : j.name">
              <span class="branch" />
              <WlCheckbox
                v-if="!auto" :model-value="checked(j)" :disabled="locked || !j.eligible"
                :data-testid="`process-${j.pid}`"
                :aria-label="`Выбрать PID ${j.pid}`" @update:model-value="v => mark(p, v, j)"
              />
              <Terminal :size="15" /><span class="truncate">{{ j.name }}</span>
            </div>
            <span :title="`PID родителя ${j.parent_pid}`">{{ j.pid }}</span>
            <span class="truncate" :title="j.ports.join(', ')">{{ j.ports.join(', ') || '—' }}</span>
            <span>{{ percent(j.cpu_percent) }}</span>
            <span>{{ memory(j.working_set) }}</span><span>{{ memory(j.private_bytes) }}</span>
          </div>
        </template>
      </section>
    </div>
    <div v-if="!auto && !game && missing && !locked" class="row stale" role="status">
      Недоступно для выбора · {{ processes(missing) }}
      <button class="link" @click="dropMissing()">
        Убрать из группы
      </button>
    </div>
    <footer class="row spread">
      <div v-if="auto" class="row total">
        {{ game ? `Снижен приоритет · ${draft.length}` : `Проекты с Node.js · ${projects.filter(p => p.root && nodeCount(p)).length}` }}
      </div>
      <div v-else class="row total">
        <span>Проекты · {{ projectCount }} из {{ projects.length }}</span>
        <span class="muted">·</span><span>{{ processes(draft.length) }}</span>
      </div>
      <WlButton v-if="game" variant="primary" :disabled="busy" @click="run('work')">
        Вернуться к работе
      </WlButton>
      <div v-else-if="!auto" class="row">
        <WlButton v-if="changed" variant="ghost" :disabled="busy" @click="reset()">
          <template #icon>
            <Undo2 :size="16" />
          </template>Отмена
        </WlButton>
        <WlButton v-else variant="ghost" :disabled="locked || (!draft.length && !roots.length)" @click="reset(true)">
          Сбросить
        </WlButton>
        <WlButton variant="primary" data-testid="apply" :disabled="!changed || locked || missing > 0" @click="run('choose')">
          <template #icon>
            <Check :size="16" />
          </template>Применить выбор
        </WlButton>
      </div>
    </footer>
  </div>
</template>

<style scoped>
.manager { height:100% }
.listing { scrollbar-width:thin; min-height:100px }
.header { position:sticky; top:0; z-index:1 }
.truncate, .name > span { overflow:hidden; text-overflow:ellipsis; white-space:nowrap }
.stale { color:var(--amber); margin-top:10px; font-size:13px }

.manager { min-height:100%; display:flex; flex-direction:column }
.context { margin-top:12px; font-size:13px; color:var(--wl-text-2) }
.context svg, .auto { flex:none; color:var(--wl-text-accent) }
.toolbar { margin:14px 0; gap:15px }
.toolbar > :first-child { flex:1; max-width:355px }
.listing { overflow:auto }
.grid { display:grid; grid-template-columns:minmax(220px,1fr) 64px 68px 60px 87px 88px;
  padding:0 18px; column-gap:12px; align-items:center; min-width:710px; text-align:right }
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
