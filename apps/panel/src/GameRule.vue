<script setup lang="ts">
import type { Scope } from './policies'
import { X } from '@lucide/vue'
import { WlSwitch } from 'legato-ui'
import { computed } from 'vue'
import { busy, current, except, game, policies, run } from './model'

const props = defineProps<{ scope: Scope }>()
const node = computed(() => props.scope === 'node')
const rule = computed(() => policies.value?.[props.scope])
const disabled = computed(() => busy.value || game.value || current.value?.automation?.isolated)
const label = computed(() => node.value ? 'Снижать приоритет Node.js во всех проектах' : 'Ставить все контейнеры на паузу')
function toggle(enabled: boolean) {
  if (!disabled.value && rule.value)
    void run({ kind: 'policy', scope: props.scope, rule: { ...rule.value, enabled } })
}
</script>

<template>
  <div v-if="rule" class="surface rule" :class="{ on: rule.enabled }">
    <div class="row spread">
      <div>
        <strong>{{ label }}</strong>
        <p class="muted">
          {{ node ? 'В «Игре» учтём и новые процессы в распознанных проектах.' : 'При входе в «Игру» сервисы перестанут отвечать. Память останется занятой.' }}
        </p>
      </div>
      <WlSwitch :model-value="rule.enabled" :disabled="disabled" :aria-label="label" :data-testid="`rule-${scope}`" @update:model-value="toggle" />
    </div>
    <p v-if="rule.enabled && !rule.except.length" class="muted">
      Исключений пока нет
    </p>
    <details v-else-if="rule.enabled">
      <summary>Исключения · {{ rule.except.length }}</summary>
      <div class="exceptions">
        <button v-for="value of rule.except" :key="value" class="row" :disabled="disabled" :title="`Убрать из исключений · ${value}`" @click="except(scope, value, false)">
          <span>{{ value }}</span><X v-if="!disabled" :size="13" />
        </button>
      </div>
    </details>
  </div>
</template>

<style scoped>
.rule { padding:12px 16px; flex:none; font-size:14px }
.rule.on { border-color:color-mix(in srgb,var(--primary) 44%,var(--line)) }
strong { font-weight:600 }
p, details { margin-top:4px; font-size:12.5px }
summary { color:var(--wl-text-accent); cursor:pointer; width:fit-content }
.exceptions { display:flex; flex-wrap:wrap; gap:6px; margin-top:7px; max-height:85px; overflow:auto }
.exceptions button { padding:4px 8px; border-radius:7px; background:var(--wl-accent-soft); max-width:100% }
.exceptions span { overflow:hidden; text-overflow:ellipsis; white-space:nowrap }
@media (max-height:620px) { .rule { padding:8px 12px } }
</style>
