<script setup lang="ts">
import type { Server, ServerScan } from './client'
import { CheckCheck, Clock3, Info, LockKeyhole, OctagonX, RefreshCw, Server as ServerIcon } from '@lucide/vue'
import { WlButton } from 'legato-ui'
import { computed, onMounted, onUnmounted, ref, shallowRef } from 'vue'
import { getServers } from './client'
import { askServer, busy, game } from './model'
import { id, memory, percent } from './selection'

const snapshot = shallowRef<ServerScan>()
const loading = ref(false)
const confirming = ref(0)
const problem = ref('')
const notice = ref('')
const updatedAt = ref('')
let mounted = true
const readOnly = computed(() => snapshot.value?.read_only ? 'В тестовом режиме доступен только просмотр.'
  : game.value ? 'Чтобы завершить сервер, вернись в «Работу».' : '')

function uptime(seconds: number) {
  const days = Math.floor(seconds / 86400)
  const hours = Math.floor(seconds / 3600) % 24
  return days ? `${days} дн. ${hours} ч` : `${hours} ч ${Math.floor(seconds / 60) % 60} мин`
}

async function scan(message = '') {
  if (loading.value || confirming.value || !mounted)
    return
  loading.value = true
  problem.value = ''
  notice.value = message
  snapshot.value = undefined
  try {
    snapshot.value = await getServers()
    updatedAt.value = new Date().toLocaleTimeString('ru-RU')
  }
  catch (e) {
    problem.value = e instanceof Error ? e.message : String(e)
  }
  finally {
    loading.value = false
  }
}

async function confirm(item: Server) {
  if (!item.root || busy.value || readOnly.value || !snapshot.value || confirming.value)
    return
  confirming.value = item.pid
  notice.value = ''
  problem.value = ''
  try {
    const done = await askServer(snapshot.value.scan, item)
    if (!done) {
      notice.value = 'Завершение отменено.'
      return
    }
  }
  catch (e) {
    problem.value = e instanceof Error ? e.message : String(e)
    return
  }
  finally {
    confirming.value = 0
  }
  await scan(`Процесс с PID ${item.pid} завершён.`)
}

onMounted(() => scan())
onUnmounted(() => { mounted = false })
</script>

<template>
  <section class="servers" :aria-busy="loading">
    <div class="row spread tools">
      <div class="row">
        <Clock3 :size="17" />
        <strong>Серверы Node.js</strong>
        <span v-if="snapshot">{{ snapshot.items.length }} · Проверено в {{ updatedAt }}</span>
      </div>
      <WlButton variant="secondary" aria-label="Обновить список серверов" :disabled="loading || busy" @click="scan()">
        <template #icon>
          <RefreshCw :size="15" />
        </template>
        Обновить
      </WlButton>
    </div>
    <p class="muted description">
      В списке серверы, которые работают от 6 часов и занимают до 1% CPU.
      За две проверки мы не увидели активных TCP-соединений. Сервер всё ещё может быть нужен.
    </p>
    <p v-if="readOnly" class="row alert">
      <LockKeyhole :size="15" />{{ readOnly }}
    </p>
    <p v-if="problem" role="alert" class="row alert">
      <Info :size="16" />{{ problem }}
    </p>
    <p v-if="notice" role="status" class="row success">
      <CheckCheck :size="16" />{{ notice }}
    </p>
    <div v-if="loading" class="empty surface" role="status">
      Проверяем нагрузку и подключения…
    </div>
    <div v-else-if="snapshot && !snapshot.items.length" class="empty surface" role="status">
      <CheckCheck :size="28" />
      Серверов с признаками простоя не нашли
    </div>
    <article v-for="item in snapshot?.items" :key="id(item)" class="surface" :aria-label="item.project">
      <div class="row identity">
        <div class="symbol">
          <ServerIcon :size="19" />
        </div>
        <div class="name">
          <div class="row">
            <h2>{{ item.project }}</h2>
            <span>PID {{ item.pid }}</span>
          </div>
          <p class="path" :title="item.root || ''">
            {{ item.root || 'Папка проекта неизвестна' }}
          </p>
        </div>
        <span v-if="!item.root || readOnly" class="row muted">
          <LockKeyhole :size="14" />Только просмотр
        </span>
        <WlButton
          v-else class="finish" variant="secondary" title="Перед завершением попросим подтверждение" :aria-label="`Завершить PID ${item.pid}`"
          :disabled="busy || !!problem" @click="confirm(item)"
        >
          <template #icon>
            <OctagonX :size="16" />
          </template>
          {{ confirming === item.pid ? 'Ждём ответа…' : 'Завершить процесс' }}
        </WlButton>
      </div>
      <dl>
        <div><dt>Работает</dt><dd>{{ uptime(item.age_seconds) }}</dd></div>
        <div><dt>Порты TCP</dt><dd>{{ item.ports.join(', ') }}</dd></div>
        <div><dt>CPU</dt><dd>{{ percent(item.cpu_percent) }}</dd></div>
        <div><dt>В ОЗУ</dt><dd>{{ memory(item.working_set) }}</dd></div>
        <div :class="{ high: item.large_private }">
          <dt>Выделено</dt><dd>{{ memory(item.private_bytes) }}</dd>
        </div>
      </dl>
      <div class="row reasons">
        <Info :size="14" />
        <span v-if="item.orphan">Родительский процесс {{ item.parent_pid }} завершился</span>
        <span v-if="item.agent_worktree">Рабочая копия Codex</span>
        <span v-if="item.large_private">Выделено от 1 ГБ</span>
      </div>
    </article>
    <p v-if="snapshot?.items.length && !readOnly" class="muted footer">
      ShiftApp ещё раз проверит сервер и запросит подтверждение. Несохранённые данные процесса могут потеряться.
    </p>
  </section>
</template>

<style scoped>
.servers { display:grid; grid-template-columns:minmax(0,1fr); gap:12px; font-size:13px }
.tools strong { font-size:14px; font-weight:550 }
.tools svg, .success, .symbol, .empty svg { color:var(--primary) }
.tools span, dt, .path, .name span { color:var(--wl-text-3); font-size:12.5px }
.description { max-width:80ch; line-height:1.5; margin:-4px 0 4px }
.alert, .high dd { color:var(--amber) }
.alert { overflow-wrap:anywhere }
.empty svg { margin:0 auto 9px }
article { padding:16px 19px 12px }
.identity { gap:12px }
.identity .finish {
  --danger:#ff958b;
  color:var(--danger);
  border:1px solid color-mix(in srgb,var(--danger) 44%,transparent);
  background:color-mix(in srgb,var(--danger) 7%,var(--wl-bg-raised));
  white-space:nowrap;
}
:global([data-wl-theme="legato"] .servers .identity .finish) { --danger:#ac321d }
.identity .finish:hover { background:color-mix(in srgb,var(--danger) 16%,var(--wl-bg-raised)) }
.symbol { display:grid; place-items:center; width:38px; height:38px; border-radius:10px; background:var(--wl-accent-soft) }
.name { min-width:0; flex:1 }
.name h2 { font-size:16px; overflow:hidden; text-overflow:ellipsis; white-space:nowrap }
.name span { flex:none; font-variant-numeric:tabular-nums }
.path { overflow-wrap:anywhere; margin-top:2px }
dl { display:grid; grid-template-columns:1.15fr 1.4fr 0.75fr 1fr 1fr; gap:12px; margin:16px 0 12px }
dd { margin:2px 0 0; font-size:15px; font-weight:550; overflow-wrap:anywhere }
.reasons { border-top:1px solid var(--line); padding-top:10px; flex-wrap:wrap; gap:6px; font-size:12.5px; color:var(--wl-text-2) }
.reasons svg { color:var(--secondary) }
.reasons span + span::before { content:'·'; margin-right:6px }
.footer { font-size:12.5px; margin:0 2px }
@media (max-width:900px) {
  article { padding:13px 15px 10px }
  dl { margin:12px 0 10px }
}
</style>
