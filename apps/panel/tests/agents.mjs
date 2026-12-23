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
      { agent: 'Codex', project: 'storefront', job: 'unit', operation: 'test', reason: 'cpu', decision: 'limit', workers: 2, ram_mib: 1536, lease_seconds: 970 },
      { agent: 'Claude', project: 'catalog', job: 'api', operation: 'docker_start', reason: 'ram', decision: 'defer', workers: 0, ram_mib: 3072, lease_seconds: 0 },
    ]
  })
  await expect(page.getByText('Отложено', { exact: true })).toBeVisible()
  await expect(page.getByText('Лимит', { exact: true })).toBeVisible()
  await capture('agents')
  await page.evaluate(() => {
    const state = window.fixture.state.agents
    const sample = { cpu: 83, free_mib: 5180, disk: { busy: 99, read_ms: 74, write_ms: 54, queue: 3.8 } }
    const incident = { at_ms: new Date(2026, 11, 22, 18, 32, 10).getTime(), game: false, cause: 'disk', outcome: 'active', end_ms: null, limited: 1, failed: 0, sample }
    window.fixture.normalGuard = state.guard
    state.guard = { active: 'disk', log_error: false, sample, incidents: [incident] }
    Object.assign(state.rows[0], { managed: true, limited: true })
    state.rows[1].reason = 'overload'
  })
  const guard = page.getByTestId('guard')
  await expect(guard).toContainText('Перегрузка · Диск C:')
  await expect(guard).toContainText('74 мс')
  await expect(page.getByText('Временно ограничен CPU')).toBeVisible()
  await guard.locator('summary').click()
  await expect(guard.locator('article')).toContainText('Групп с лимитом CPU на пике · 1')
  await capture('overload')
  await page.evaluate(() => {
    const protection = window.fixture.state.agents.guard
    protection.active = null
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
  await page.getByTestId('work').click()
  await expect(page.getByTestId('work')).toHaveAttribute('aria-pressed', 'true')
  await page.getByTestId('agents').click()
  await toggle.click()
  await expect(toggle).not.toBeChecked()
  await page.getByTestId('overview').click()
  await expect(page.getByTestId('choose')).toBeVisible()
}
