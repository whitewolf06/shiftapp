// This module is only injected into the browser test context. It never ships in dist.
export function installTestClient(version) {
  const outside = '721~cargo.exe~whiteui~14.70~915~worktree~1|815~game.exe~~20.40~4070~foreground~0|424~Code.exe~~6.20~601~desktop~0'
  const applications = [
    { path: 'C:\\Programs\\Microsoft VS Code\\Code.exe', count: 9, cpu: 8.4, ram: 1845000000, eco: true },
    { path: 'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe', count: 13, cpu: 5.7, ram: 3175000000, eco: true },
    { path: 'D:\\Tools\\Telegram Desktop\\Telegram.exe', count: 1, cpu: 1.2, ram: 418000000, eco: false },
    { path: 'D:\\Programs\\Blender Foundation\\blender.exe', count: 1, cpu: 0.5, ram: 1657472000, eco: true },
    { path: 'D:\\Editors\\Alternative\\Code.exe', count: 2, cpu: 0.4, ram: 172000000, eco: true },
  ]
  const outsideDocker = 'ff391e4090ab~storefront-worker-1~storefront~3.70~128~late~0'
  const member = (pid, port, cpu, ram, bytes, name = 'node.exe', eligible = true) => ({
    name, pid, creation: `13345678901234${ pid}`, parent_pid: 1234, cpu_percent: cpu, eligible,
    working_set: ram * 1e6, private_bytes: bytes * 1e6, ports: port ? [port] : [],
  })
  const project = (name, root, members) => {
    const sum = key => members.reduce((n, m) => n + m[key], 0)
    return { name, root, members, working_set: sum('working_set'), private_bytes: sum('private_bytes'), cpu_percent: sum('cpu_percent') }
  }
  const diagnostics = {
    recording: false, automatic: false, auto: false, bytes: 0, limit: 1024 ** 3,
    samples: 0, files: 0, latest: null, error: null,
  }
  const record = (automatic) => {
    diagnostics.marks = 0
    diagnostics.recording = true
    diagnostics.automatic = automatic
    diagnostics.files++
    diagnostics.samples = 161
    diagnostics.bytes += 31 * 1024
    diagnostics.latest = {
      disk_c_busy_pct: 13, disk_c_queue: 0.23, disk_c_read_ms: 0.54, disk_c_write_ms: 1.2, disk_c_age_ms: 245,
      cpu_pct: 97.4, cpu_temp_c: null, gpu_pct: 81, gpu_temp_c: 62, vram_used_mib: 7120, vram_total_mib: 16384,
      ram_available_mib: 11776, ram_total_mib: 65536, commit_free_mib: 330, node_cpu_pct: 6.5, node_ws_mib: 2873,
      wsl_cpu_pct: 16.3, wsl_ws_mib: 2276, group_cpu_pct: 1.1, group_ws_mib: 783,
      growth: '8124 node.exe [whiteui] · 4096 МиБ · большой объём', cores: '43|99|33|28',
      foreground_cpu_pct: 34.9, foreground_ws_mib: 10024,
      outside, outside_docker: outsideDocker,
    }
  }
  const state = {
    version,
    apps: { rules: [], pending: 0, applied: {} },
    agents: { enabled: false, log: 'off', log_error: false, rows: [], executable: 'C:\\Tools\\ShiftApp\\shift-mcp.exe' },
    diagnostics,
    mark_key: true,
    automation: { enabled: false, startup: false, owned: false, held: false, isolated: true, paths: [], warning: null },
    policies: { node: { enabled: false, except: [] }, docker: { enabled: false, except: [] } },
    docker: { pending: 0, items: [] },
    active: false, busy: false, members: [], pending_count: 0, error: null, light: false, keys: [true, true, false],
    cpu: 32, ram: 53, total_ram: 64e9, title: 'Выбери проект', page: 'overview', navigation: 1,
  }
  const disk = { busy: 12, read_ms: 0.84, write_ms: 1.2, queue: 0.18 }
  state.agents.guard = { active: null, log_error: false, incidents: [], sample: { cpu: 32, free_mib: 30584, disk } }
  Object.assign(state.agents.guard, { settings: { mode: 'auto', hotkey: true, telemetry: true }, key_registered: true })
  const list = [
    project('whiteui', 'C:\\Example\\whiteui', [member(8124, 5173, 6, 842, 1120), member(9912, null, 2.1, 179, 248, 'esbuild.exe')]),
    project('whitelife', 'C:\\Example\\whitelife', [member(9021, 3000, 1.5, 946, 1070), member(9022, 3001, 2.7, 1221, 1748)]),
    project('aikariv2', 'C:\\Example\\aikariv2', [member(7421, 5174, 3.4, 666, 938)]),
    project('whiteui', 'D:\\Sandbox\\whiteui', [member(5612, 8080, 0.2, 77, 120), member(5678, 8081, 0.3, 99, 172, 'node.exe', false)]),
    project('Проект не определён', null, [member(1234, 4000, 1.4, 320, 924)]),
  ]
  const container = (key, name, details = {}) => ({
    id: key.repeat(64).slice(0, 64), name, project: name.split('-')[0], started: '2026-12-16T09:38:00Z',
    running: true, paused: false, nano: 0, period: 0, quota: 0, ...details,
  })
  const containers = [
    container('a42d1b84b735', 'storefront-api-1', { nano: 1e9 }),
    container('4be1d9313f2c', 'storefront-worker-1'),
    container('72f54a9e52c2', 'studio-search-1', { quota: 50_000, period: 100_000 }),
    container('ef2f563aa9b1', 'studio-postgres-1', { paused: true }),
    container('8cdd309ff587', 'catalog-preview-1', { running: false }),
    container('bf1bb1d2cbb5', 'catalog-background-jobs-with-a-long-service-name-1', { nano: 100_000_000 }),
  ]
  const servers = [
    { ...member(8124, 5173, 0.1, 1746, 22600), project: 'whiteui', root: 'C:\\Example\\whiteui',
      age_seconds: 120300, orphan: true, agent_worktree: false, large_private: true },
    { ...member(7421, 5174, 0.3, 416, 654), project: 'aikariv2', root: 'C:\\Example\\.codex\\worktrees\\98de\\aikariv2',
      age_seconds: 42660, orphan: false, agent_worktree: true, large_private: false },
    { ...member(2391, 4000, 0, 198, 245), project: 'Проект не определён', root: null,
      age_seconds: 24000, orphan: true, agent_worktree: false, large_private: false },
  ]
  const actions = []
  const stats = {
    processors: 16, wsl_cpu: 183.3, wsl_ram: 5.2e9,
    items: containers.map(({ id, started }, i) => ({
      id, started, cpu: [73.7, 52.8, 9.1, 0, null, 0.9][i], ram: [345e6, 154e6, 1.3e9, 215e6, null, 76e6][i],
    })),
  }
  if (location.hash === '#failed')
    state.watch = ['C:\\Example\\whiteui']
  window.fixture = { state, list, actions, containers, stats, servers, applications, scan: 0, sizes: 0 }
  window.__TAURI__ = {
    window: {
      getCurrentWindow: () => ({
        close: () => actions.push('close'),
        isMaximized: () => {
          window.fixture.sizes++
          return false
        },
        toggleMaximize: () => actions.push('maximize'),
        minimize: () => actions.push('minimize'),
      }),
    },
    core: {
      async invoke(command, { request }) {
        if (command !== 'panel')
          throw new Error('Wrong endpoint')
        const { kind } = request
        actions.push(kind)
        if (kind === 'loaded')
          window.fixture.error = request.error
        if (kind === 'projects' && location.hash === '#failed')
          throw new Error('Ошибка чтения списка')
        if (kind === 'projects')
          return structuredClone(list)
        if (kind === 'servers') {
          const fixture = window.fixture
          if (fixture.serverError)
            throw new Error(fixture.serverError)
          return { scan: ++fixture.scan, items: structuredClone(servers), read_only: !!fixture.readOnly }
        }
        if (kind === 'confirmserver') {
          const fixture = window.fixture
          fixture.lastQuestion = request
          const i = servers.findIndex(s => s.pid === request.pid && s.creation === request.creation)
          if (i < 0 || !servers[i].root || request.scan !== fixture.scan || state.active || fixture.readOnly)
            throw new Error('Список устарел')
          if (!fixture.approved)
            return null
          servers.splice(i, 1)
          return structuredClone({ ...state, completed: request.pid })
        }
        if (kind === 'containerstats') {
          const fixture = window.fixture
          if (fixture.statsError)
            throw new Error(fixture.statsError)
          if (fixture.statsPending)
            await fixture.statsPending
          return structuredClone(stats)
        }
        if (kind === 'containers') {
          if (window.fixture.offline)
            throw new Error('Docker недоступен')
          return containers.map((c) => {
            const item = state.active && state.docker.items.find(d => d.id === c.id && d.started === c.started)
            if (!item)
              return structuredClone(c)
            return item.mode === 'pause' ? { ...c, paused: true } : { ...c, nano: item.milli * 1e6 }
          })
        }
        if (kind === 'policy') {
          if (state.active || state.automation.isolated)
            throw new Error('Правила заблокированы')
          state.policies[request.scope] = structuredClone(request.rule)
        }
        if (kind === 'docker') {
          if (window.fixture.rejectDocker)
            throw new Error('Контейнер перезапущен')
          state.docker.items = structuredClone(request.items)
        }
        if (kind === 'mark')
          diagnostics.marks = (diagnostics.marks || 0) + 1
        if (kind === 'outside')
          return { game_since: state.game_since, outside, outside_docker: outsideDocker }
        if (kind === 'history' || kind === 'recent') {
          const file = '01797582720000000000'
          const older = '01797582000000000000'
          const old = request.file === older
          const live = kind === 'recent'
          const samples = diagnostics.samples
          const start = live && request.session === diagnostics.files ? request.after : 0
          const utc = i => new Date(1797582720000 + i * 1000).toISOString()
          const rows = Array.from({ length: samples - start }, (_, j) => {
            const i = j + start
            const game = i >= 81 && i < 130
            const peak = 1 / (1 + ((i - 66) / 6) ** 2)
            const cpu = i === 66 ? 97.4 : (game ? 40 : 55) + Math.sin(i * .62) * 7 + Math.sin(i * .15) * 8 + peak * 30
            const usage = game ? 5 + 2 * Math.sin(i) : 19 + Math.sin(i * .41) * 5 + 24 * peak
            const row = {
              shiftapp_utc: utc(i), elapsed_ms: String(i * 1000), game: game ? '1' : '0',
              ...(game ? { outside, outside_docker: outsideDocker } : {}),
              mark: i === 80 ? '1' : '0', group_cpu_pct: game ? '10' : '34', group_ws_mib: game ? '930' : '984',
              ram_available_mib: String(Math.round(11776 + 500 * Math.cos(i / 20))), ram_total_mib: '65536',
              gpu_pct: String(Math.round((game ? 75 : 21) + Math.cos(i / 8) * 6 + Math.sin(i) * 3)),
              vram_used_mib: game ? '7200' : '3270', vram_total_mib: '16384',
              cpu_pct: cpu.toFixed(2), cores: '100|20|15|100', top_cpu: '8124 node.exe 18%',
              branches: [
                `1797582700000~Codex.exe #30 → node.exe #8124 [whiteui]~${usage.toFixed(2)}~1800~6~30-91`,
                '1797582700400~MsMpEng.exe #2156~4.9~410~1~2156-84',
                '1797582700300~Chrome.exe #2108~3.5~2600~11~2108-51',
              ].join('|'),
            }
            if (!old && i !== 46) {
              Object.assign(row, { foreground_exe: 'Racer.exe', foreground_pid: '55', foreground_creation: '650', frame_state: 'displayed', frame_peak_ms: i === 66 ? '120' : '16', frame_us: [i === 66 ? 120000 : 16000, ...Array.from({ length: 60 }, () => 16000)].join('|') })
              const t = i - i % 2
              const spike = 1 / (1 + ((t - 42) / 3) ** 2)
              row.disk_c_busy_pct = String(Math.round(7 + Math.cos(t / 4) * 4 + spike * 91))
              row.disk_c_queue = t === 40 ? '3.6' : '0.08'
              row.disk_c_read_ms = t === 40 ? '125.5' : '0.42'
              row.disk_c_write_ms = '1.7'
              row.disk_c_age_ms = String((i % 2) * 1000 + 160)
            }
            if (i === 80)
              row.growth = '8124 node.exe [whiteui] · 1800 МиБ · рост с 400 МиБ'
            if (!old && i % 2 === 0) {
              row.docker_elapsed_ms = String(i * 1000)
              row.docker = [
                `4be1d9313f2c~storefront-worker-1~storefront~${game ? 0 : usage.toFixed(2)}~3350~${Number(game)}`,
                `a42d1b84b735~storefront-api-1~storefront~${game ? 0 : (7 + Math.sin(i) * 2).toFixed(2)}~985~${Number(game)}`,
                `72f54a9e52c2~data-postgres~data~${(3 + Math.sin(i)).toFixed(2)}~1920~0`,
              ].join('|')
            }
            return row
          })
          const disk = old ? [] : [[40, 'disk_latency', 125.5], [42, 'disk', 96], [66, 'frame', 120]]
          const events = [...disk, [66, 'cpu', 97.4], [80, 'mark'], [81, 'game'], [130, 'work']]
            .map(([at, kind, value = null]) => ({ at, kind, value, utc: utc(at) }))
          const page = { start, count: samples, rows, events, marks: [80], has_docker: !old, has_disk: !old }
          if (live)
            return { ...page, session: diagnostics.files, first: 0, file: null, files: [] }
          return { ...page, file: old ? older : file, files: [file, older] }
        }
        if (kind === 'pickgame')
          return 'C:\\Games\\Racer.exe'
        if (kind === 'configure')
          Object.assign(state.automation, request.rules)
        if (kind === 'agents')
          Object.assign(state.agents, request.settings)
        if (kind === 'cancel_priority') {
          const row = state.agents.priority.find(r => r.id === request.id && ['waiting', 'ready'].includes(r.phase))
          if (!row)
            throw new Error('Unknown queue item')
          Object.assign(row, { phase: 'cancelled', reason: 'cancelled' })
        }
        if (kind === 'protection')
          Object.assign(state.agents.guard, { settings: request.settings, key_registered: request.settings.hotkey })
        if (kind === 'relieve')
          Object.assign(state.agents.guard, { active: 'manual', stage: 'limited', incidents: [{ at_ms: 8000, end_ms: null, game: state.active, cause: 'manual', stage: 'limited', sample: state.agents.guard.sample, outcome: 'active', limited: 0, failed: 0 }] })
        if (kind === 'releaseload')
          Object.assign(state.agents.guard, { active: null, stage: null, incidents: [{ ...state.agents.guard.incidents[0], end_ms: 12000, outcome: 'released' }] })
        if (kind === 'trace')
          return window.fixture.trace
        if (kind === 'applist')
          return structuredClone(window.fixture.applications)
        if (kind === 'appicons') {
          const icons = {}
          const canvas = document.createElement('canvas')
          canvas.width = canvas.height = 48
          const ctx = canvas.getContext('2d')
          const badges = [['#2274c7', '‹›'], ['#088769', 'C'], ['#2797cb', 'T'], ['#d76924', 'B']]
          for (const [i, [color, label]] of badges.entries()) {
            ctx.clearRect(0, 0, 48, 48)
            ctx.beginPath()
            ctx.roundRect(1, 1, 46, 46, 12)
            ctx.fillStyle = color
            ctx.fill()
            ctx.fillStyle = 'white'
            ctx.font = 'bold 29px Segoe UI'
            ctx.textAlign = 'center'
            ctx.fillText(label, 24, 34)
            icons[applications[i].path] = canvas.toDataURL()
          }
          return icons
        }
        if (kind === 'applications') {
          if (state.active)
            throw new Error('Режим игры')
          state.apps.rules = request.rules
        }
        if (kind === 'status') {
          disk.busy = [12, 12, 18, 18, 49, 49, 23, 23, 8, 8, 14, 14][actions.length % 12]
          state.cpu = 25 + Math.round(16 * Math.sin(actions.length) + 10 * Math.cos(actions.length / 3))
          state.ram = 51 + Math.round(2 * Math.cos(actions.length / 5))
        }
        if (kind === 'choose') {
          state.members = request.members
          state.watch = request.watch
        }
        if (kind === 'game' || kind === 'work') {
          state.active = kind === 'game'
          state.apps.applied = Object.fromEntries(window.fixture.applications.filter(a => state.active && state.apps.rules.some(r => r.path === a.path)).map(a => [a.path, a.count]))
          state.apps.pending = Object.values(state.apps.applied).reduce((n, count) => n + count, 0)
          state.game_since = state.active ? '2026-12-15T00:00:00.000' : null
          state.pending_count = state.active ? state.members.length : 0
          state.docker.pending = !state.active ? 0 : state.policies.docker.enabled
            ? containers.filter(c => c.running && !c.paused && !state.policies.docker.except.includes(c.name)).length
            : state.docker.items.length
        }
        if (kind === 'autoenable' || kind === 'autodisable')
          diagnostics.auto = kind === 'autoenable'
        if (kind === 'record' || (kind === 'game' && diagnostics.auto && !diagnostics.recording))
          record(kind === 'game')
        if (kind === 'stoprecord' || (kind === 'work' && diagnostics.automatic)) {
          diagnostics.recording = false
          diagnostics.automatic = false
          diagnostics.latest = null
        }
        if (kind === 'theme')
          state.light = !state.light
        return structuredClone(state)
      },
    },
  }
}
