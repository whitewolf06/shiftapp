// This module is only injected into the browser test context. It never ships in dist.
export function installTestClient() {
  const member = (pid, port, cpu, ram, bytes, name = 'node.exe', eligible = true) => ({
    name, pid, creation: `13345678901234${ pid}`, parent_pid: 1234, cpu_percent: cpu, eligible,
    working_set: ram * 1e6, private_bytes: bytes * 1e6, ports: port ? [port] : [],
  })
  const project = (name, root, members) => {
    const sum = key => members.reduce((n, m) => n + m[key], 0)
    return { name, root, members, working_set: sum('working_set'), private_bytes: sum('private_bytes'), cpu_percent: sum('cpu_percent') }
  }
  const state = {
    active: false, busy: false, members: [], pending_count: 0, error: null, light: false, keys: [true, true, false],
    cpu: 32, ram: 53, total_ram: 64e9, title: 'Выбери проект', page: 'overview', navigation: 1,
  }
  const list = [
    project('whiteui', 'C:\\Example\\whiteui', [member(8124, 5173, 6, 842, 1120), member(9912, null, 2.1, 179, 248, 'esbuild.exe')]),
    project('whitelife', 'C:\\Example\\whitelife', [member(9021, 3000, 1.5, 946, 1070), member(9022, 3001, 2.7, 1221, 1748)]),
    project('aikariv2', 'C:\\Example\\aikariv2', [member(7421, 5174, 3.4, 666, 938)]),
    project('whiteui', 'D:\\Sandbox\\whiteui', [member(5612, 8080, 0.2, 77, 120), member(5678, 8081, 0.3, 99, 172, 'node.exe', false)]),
    project('Проект не определён', null, [member(1234, 4000, 1.4, 320, 924)]),
  ]
  const actions = []
  window.fixture = { state, list, actions }
  window.__TAURI__ = {
    window: {
      getCurrentWindow: () => ({
        close: () => actions.push('close'),
        isMaximized: () => false,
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
        if (kind === 'status') {
          state.cpu = 25 + Math.round(16 * Math.sin(actions.length) + 10 * Math.cos(actions.length / 3))
          state.ram = 51 + Math.round(2 * Math.cos(actions.length / 5))
        }
        if (kind === 'choose')
          state.members = request.members
        if (kind === 'game' || kind === 'work') {
          state.active = kind === 'game'
          state.pending_count = state.active ? state.members.length : 0
        }
        if (kind === 'theme')
          state.light = !state.light
        return structuredClone(state)
      },
    },
  }
}
