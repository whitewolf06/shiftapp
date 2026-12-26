import type { AgentJob, PriorityJob } from '../src/agents'
import { describe, expect, it } from 'vitest'
import { requests } from '../src/agentRequests'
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

describe('agent request views', () => {
  const grant: AgentJob = { job: 'unit', agent: 'Codex', project: 'shop', operation: 'test', decision: 'limit', reason: 'cpu', workers: 1, ram_mib: 512, lease_seconds: 90 }
  const queued: PriorityJob = { id: 'f'.repeat(32), project: 'portal', job: 'ui', phase: 'waiting', reason: 'ram', operation: 'test' }
  it('keeps decisions, real work and one-off deferrals separate', () => {
    const board = requests([grant, { ...grant, job: 'e2e', managed: true, limited: true },
      { ...grant, job: 'old', decision: 'defer', workers: 0 }, { ...grant, job: 'new', decision: 'defer', workers: 0 }], [queued])
    expect(board.lanes.ready[0]).toMatchObject({ job: 'unit', capped: true, lease: 2 })
    expect(board.lanes.running[0]).toMatchObject({ job: 'e2e', detail: 'Временно ограничен CPU' })
    expect(board.lanes.waiting[0]).toMatchObject({ operation: 'test', cancelId: queued.id })
    expect(board.active).toHaveLength(3)
    expect(board.history.map(item => item.job)).toEqual(['new', 'old'])
    expect(board.history.every(item => !item.cancelId)).toBe(true)
  })
  it('allows cancellation only until the runner claims a job', () => {
    const item = (patch: Partial<PriorityJob>) => requests([], [{ ...queued, ...patch }]).active[0]
    expect(item({ phase: 'ready' })?.cancelId).toBe(queued.id)
    expect(item({ phase: 'running', managed: false })).toMatchObject({ phase: 'ready', cancelId: undefined })
    expect(item({ phase: 'running', managed: true })).toMatchObject({ phase: 'running', cancelId: undefined })
    for (const phase of ['done', 'cancelled', 'failed', 'expired'] as const) {
      const board = requests([], [{ ...queued, phase }])
      expect(board.active).toHaveLength(0)
      expect(board.results[0]).toMatchObject({ phase, cancelId: undefined })
    }
  })
  it('supports older builds and validates optional queue fields', () => {
    const valid = (patch: object) => validAgents({ enabled: true, log: 'off', log_error: false, executable: null, rows: [], priority: [{ ...queued, ...patch }] })
    expect(valid({ operation: undefined })).toBe(true)
    expect(valid({ managed: false, workers: 2, ram_mib: 2048, requested_at_ms: Date.now() })).toBe(true)
    for (const patch of [{ id: 'wrong' }, { operation: 'docker_start' }, { phase: 'unknown' }, { workers: 0 }, { ram_mib: -10 }, { requested_at_ms: 1.2 }, { managed: 'yes' }])
      expect(valid(patch)).toBe(false)
  })
})
