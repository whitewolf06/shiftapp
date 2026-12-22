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

  it('rejects unknown actions, excessive lists and invalid reservations', () => {
    const job = { agent: 'MCP', project: 'demo', job: 'unit', operation: 'test', reason: 'cpu', decision: 'defer', workers: 0, ram_mib: 256, lease_seconds: 0 }
    const state = { enabled: true, log: 'off', log_error: false, executable, rows: [job] }
    expect(validAgents(state)).toBe(true)
    for (const delta of [{ workers: -1 }, { operation: 'toString' }, { decision: 'run' }, { reason: {} }])
      expect(validAgents({ ...state, rows: [{ ...job, ...delta }] })).toBe(false)
    expect(validAgents({ ...state, rows: Array.from({ length: 65 }, () => job) })).toBe(false)
    expect(validAgents({ ...state, rows: null })).toBe(false)
  })
})
