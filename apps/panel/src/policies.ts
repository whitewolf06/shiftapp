export type Scope = 'node' | 'docker'
export interface Rule {
  enabled: boolean
  except: string[]
}
export type Policies = Record<Scope, Rule>
export interface PolicyAction {
  kind: 'policy'
  scope: Scope
  rule: Rule
}

function validRule(rule: unknown): rule is Rule {
  if (!rule || typeof rule !== 'object' || !('enabled' in rule) || !('except' in rule))
    return false
  return typeof rule.enabled === 'boolean' && Array.isArray(rule.except)
    && rule.except.length <= 256 && rule.except.every(s => typeof s === 'string' && s.length > 0)
}

export function validPolicies(data: unknown): data is Policies {
  return !!data && typeof data === 'object' && 'node' in data && 'docker' in data
    && validRule(data.node) && validRule(data.docker)
}

export function toggleException(rule: Rule, value: string, keep: boolean): Rule {
  const rest = rule.except.filter(s => s !== value)
  return { enabled: rule.enabled, except: keep ? [...rest, value] : rest }
}
