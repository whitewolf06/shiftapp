import assert from 'node:assert/strict'
import { expect } from '@playwright/test'

export async function openGroupTab(page, tab) {
  if (!await page.getByTestId(tab).isVisible())
    await page.getByTestId('group').click()
  await page.getByTestId(tab).click()
}

// Isolated fixture. No mode changes, production bridge or Docker daemon.
export async function checkGroup(page) {
  const click = name => page.getByRole('button', { name, exact: true }).click()
  await page.getByTestId('group').click()
  await expect(page.getByTestId('summary')).toHaveAttribute('aria-current', 'page')
  const scans = () => page.evaluate(() => window.fixture.actions.filter(k => ['projects', 'applist', 'containers', 'servers'].includes(k)))
  assert.deepEqual(await scans(), [])
  await click('Добавить приложение')
  const dialog = page.getByRole('dialog')
  await dialog.getByRole('textbox').fill('Google')
  await dialog.getByRole('button', { name: 'Эко' }).click()
  await expect(dialog).toHaveCount(0)
  await expect(page.locator('.summary')).toContainText('chrome.exe', { ignoreCase: true })
  assert.deepEqual(await scans(), ['applist'])
  await openGroupTab(page, 'projects')
  const project = page.getByRole('checkbox', { name: 'Выбрать whitelife', exact: true }).first()
  await project.check()
  await page.getByTestId('summary').click()
  await click('Остаться')
  await expect(project).toBeChecked()
  await page.getByTestId('summary').click()
  await click('Сбросить и перейти')
  await expect(page.locator('.summary')).toBeVisible()
  assert.deepEqual(await scans(), ['applist', 'projects'])
  await openGroupTab(page, 'docker')
  const container = page.getByRole('checkbox', { name: 'Выбрать storefront-api-1', exact: true })
  await container.check()
  await page.getByTestId('summary').click()
  await click('Остаться')
  await expect(container).toBeChecked()
  await page.getByTestId('summary').click()
  await click('Сбросить и перейти')
  await expect(page.locator('.summary')).toBeVisible()
  assert.deepEqual(await scans(), ['applist', 'projects', 'containers'])
  await page.evaluate(() => {
    const { state } = window.fixture
    state.revision = 1
    const api = window.__TAURI__.core
    const original = api.invoke
    api.invoke = async (command, args) => {
      const request = args.request
      if (request.kind !== 'pulse')
        return original(command, args)
      window.fixture.actions.push(request.details ? 'details' : 'pulse')
      if (request.revision !== state.revision)
        return structuredClone(state)
      const { busy, error, light, cpu, ram, total_ram, diagnostics, agents, page, navigation } = state
      return structuredClone({
        partial: true, revision: state.revision, details: request.details, busy, error, light, cpu, ram, total_ram, diagnostics,
        agents: request.details ? agents : { ...agents, rows: [], executable: null }, page, navigation,
      })
    }
  })
  await page.waitForFunction(() => window.fixture.actions.includes('pulse'))
  await expect(page.locator('.summary')).toContainText('chrome.exe', { ignoreCase: true })
  await page.getByTestId('agents').click()
  await expect(page.getByText('Подключение по MCP')).toBeVisible()
  assert.ok(await page.evaluate(() => window.fixture.actions.includes('details')))
  await page.evaluate(() => {
    const { state } = window.fixture
    state.page = 'servers'
    state.navigation++
  })
  await expect(page.getByTestId('servers')).toHaveAttribute('aria-current', 'page')
  await expect(page.getByRole('article')).toHaveCount(3)
  await page.evaluate(() => {
    const { state } = window.fixture
    state.revision += 2
    state.policies.docker = { enabled: true, except: ['storefront-api-1'] }
  })
  await page.getByTestId('group').click()
  await expect(page.locator('.summary')).toContainText('storefront-api-1')
}
