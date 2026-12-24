import { expect } from '@playwright/test'

export async function checkAgents(page, capture) {
  await page.getByTestId('agents').click()
  const toggle = page.getByRole('switch', { name: 'Разрешить подключение агентов' })
  await expect(toggle).not.toBeChecked()
  await expect(page.getByTestId('agent-config')).toContainText('--ensure-skill')
  await page.getByText('JSON', { exact: true }).click()
  await expect(page.getByTestId('agent-config')).toContainText('mcpServers')
  await page.getByText('Правило', { exact: true }).click()
  await expect(page.getByTestId('agent-config')).toContainText('get_skill')
  await page.getByText('Codex', { exact: true }).click()
  await capture('agents-connect')
  await toggle.click()
  await expect(toggle).toBeChecked()
  await expect(page.getByText(/Пока нет заявок/)).toBeVisible()
  await page.getByText('Подробно', { exact: true }).click()
  await expect(page.getByText(/Добавляем замеры CPU/)).toBeVisible()
  await page.evaluate(() => {
    window.fixture.state.agents.rows = [
      { agent: 'Codex', project: 'storefront', job: 'unit', operation: 'test', reason: 'cpu', decision: 'limit', workers: 2, ram_mib: 1536, lease_seconds: 970, requested_at_ms: new Date(2026, 11, 24, 23, 59, 58).getTime() },
      { agent: 'Claude', project: 'catalog', job: 'api', operation: 'docker_start', reason: 'ram', decision: 'defer', workers: 0, ram_mib: 3072, lease_seconds: 0, requested_at_ms: new Date(2026, 11, 25, 0, 2, 3).getTime() },
    ]
  })
  await expect(page.getByText('Отложено', { exact: true })).toBeVisible()
  await expect(page.getByText('Лимит', { exact: true })).toBeVisible()
  await expect(page.locator('.job time')).toHaveText([/24\.12.*23:59:58/, /25\.12.*00:02:03/])
  await capture('agents')
  await page.evaluate(() => {
    const state = window.fixture.state.agents
    const sample = { cpu: 83, free_mib: 5180, disk: { busy: 99, read_ms: 74, write_ms: 54, queue: 3.8 } }
    const incident = { at_ms: new Date(2026, 11, 22, 18, 32, 10).getTime(), game: false, cause: 'combined', outcome: 'active', end_ms: null, limited: 1, failed: 0, sample }
    window.fixture.normalGuard = state.guard
    Object.assign(incident, { stage: 'limited', points: 3, signals: [false, false, true, true] })
    sample.lag_ms = 712
    state.guard = { ...state.guard, active: 'combined', stage: 'limited', sample, incidents: [incident] }
    window.fixture.trace = [-2000, 0, 2000].map((t, i) => ({ at_ms: incident.at_ms + t, sample: i === 1 ? sample : { cpu: i === 0 ? 63 : 45, free_mib: 5400, disk: null, lag_ms: 20 } }))
    Object.assign(state.rows[0], { managed: true, limited: true })
    state.rows[1].reason = 'overload'
  })
  const guard = page.getByTestId('guard')
  await expect(guard).toContainText('Перегрузка · Несколько признаков')
  await expect(guard).toContainText('До 5% CPU на группу')
  await expect(guard).toContainText('74 мс')
  await expect(page.getByText('Временно ограничен CPU')).toBeVisible()
  await guard.locator('summary').click()
  await expect(guard.locator('article')).toContainText('Групп с лимитом CPU на пике · 1')
  await guard.getByRole('button', { name: /Замеры до и после/ }).click()
  await expect(guard.locator('tbody tr')).toHaveCount(3)
  await expect(guard.locator('tr.focus')).toContainText('712')
  await capture('overload')
  await page.evaluate(() => {
    const protection = window.fixture.state.agents.guard
    protection.active = null
    protection.stage = null
    protection.sample = { cpu: 14, free_mib: 10480, disk: null }
    const event = protection.incidents[0]
    Object.assign(event, { outcome: 'recovered', end_ms: event.at_ms + 14000 })
  })
  await expect(guard.locator('article')).toContainText('Нагрузка снизилась · 14 с')
  await expect(guard).toContainText('Ждём показаний')
  await page.evaluate(() => {
    window.fixture.state.agents.guard = window.fixture.normalGuard
    window.fixture.state.active = true
    window.fixture.state.agents.rows = []
  })
  await expect(toggle).toBeDisabled()
  await page.getByText('Выкл.', { exact: true }).click()
  await expect(page.getByText(/Запись выключена/)).toBeVisible()
  await page.evaluate(() => { window.fixture.state.active = false })
  await expect(toggle).toBeEnabled()
  await toggle.click()
  await expect(toggle).not.toBeChecked()
}

export async function checkAgentsOnly(page) {
  const toggle = page.getByRole('switch', { name: 'Разрешить подключение агентов' })
  await page.getByTestId('agents').click()
  await toggle.click()
  await expect(toggle).toBeChecked()
  await page.getByTestId('overview').click()
  await page.getByTestId('game').click()
  await expect(page.getByTestId('game')).toHaveAttribute('aria-pressed', 'true')
  await page.getByTestId('automation').click()
  const panel = page.getByTestId('protection')
  await panel.getByText('Выкл.', { exact: true }).click()
  await expect(panel).toContainText('Снизить нагрузку можно вручную')
  await panel.getByRole('button', { name: 'Снизить нагрузку' }).click()
  await expect(panel).toContainText('Ручной сброс активен')
  await panel.getByRole('button', { name: 'Отменить сброс' }).click()
  await expect(panel.getByRole('button', { name: 'Снизить нагрузку' })).toBeVisible()
  await panel.getByText('Авто', { exact: true }).click()
  await expect(panel).toContainText('снизим нагрузку и покажем результат')
  await page.getByTestId('overview').click()
  await page.getByTestId('work').click()
  await expect(page.getByTestId('work')).toHaveAttribute('aria-pressed', 'true')
  await page.getByTestId('agents').click()
  await toggle.click()
  await expect(toggle).not.toBeChecked()
  await page.getByTestId('overview').click()
  await expect(page.getByTestId('choose')).toBeVisible()
}
