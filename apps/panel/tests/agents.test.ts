import { describe, expect, it } from 'vitest'
import { connection, validAgents } from '../src/agents'

describe('agent integration', () => {
  const executable = 'C:\\My apps\\ShiftApp\\shift-mcp.exe'
  it('quotes the adapter path and opts in to a single shared skill only for Codex', () => {
    const config = JSON.parse(connection('json', executable))
    expect(config.mcpServers.shiftapp).toEqual({ command: executable, args: [] })
    const toml = connection('codex', executable)
    expect(toml).toContain(JSON.stringify(executable))
    expect(toml).toContain('--ensure-skill')
    expect(connection('rule', executable)).not.toContain(executable)
  })

  it('accepts absent sensors and rejects malformed incidents and impossible readings', () => {
    const state = { enabled: false, log: 'off', log_error: false, executable, rows: [] }
    const sample = { cpu: null, free_mib: 1700, disk: null }
    const event = { at_ms: 10, end_ms: null, game: true, cause: 'ram', outcome: 'active', limited: 1, failed: 0, sample }
    const guard = { active: 'ram', log_error: false, incidents: [event], sample }
    expect(validAgents({ ...state, guard })).toBe(true)
    for (const delta of [{ active: 'constructor' }, { incidents: Array.from({ length: 33 }, () => event) }, { sample: { ...sample, cpu: 102 } }])
      expect(validAgents({ ...state, guard: { ...guard, ...delta } })).toBe(false)
    for (const delta of [{ outcome: 'wrong' }, { limited: -1 }, { sample: {} }, { at_ms: Number.MAX_SAFE_INTEGER }])
      expect(validAgents({ ...state, guard: { ...guard, incidents: [{ ...event, ...delta }] } })).toBe(false)
    expect(connection('rule', executable)).toContain('runner --run')
  })

  it('rejects unknown actions, excessive lists and invalid reservations', () => {
    const job = { agent: 'MCP', project: 'demo', job: 'unit', operation: 'test', reason: 'cpu', decision: 'defer', workers: 0, ram_mib: 256, lease_seconds: 0 }
    const state = { enabled: true, log: 'off', log_error: false, executable, rows: [job] }
    expect(validAgents(state)).toBe(true)
    expect(validAgents({ ...state, rows: [{ ...job, requested_at_ms: Date.now() }] })).toBe(true)
    for (const requested_at_ms of [-1, 1.5, '12:30', Number.MAX_SAFE_INTEGER, null])
      expect(validAgents({ ...state, rows: [{ ...job, requested_at_ms }] })).toBe(false)
    for (const delta of [{ workers: -1 }, { operation: 'toString' }, { decision: 'run' }, { reason: {} }, { managed: 'yes' }, { limited: 2 }])
      expect(validAgents({ ...state, rows: [{ ...job, ...delta }] })).toBe(false)
    expect(validAgents({ ...state, rows: Array.from({ length: 65 }, () => job) })).toBe(false)
    expect(validAgents({ ...state, rows: null })).toBe(false)
  })
})
