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
  await page.evaluate(() => {
    const { state } = window.fixture
    state.page = 'servers'
    state.navigation++
  })
  await expect(page.getByTestId('servers')).toHaveAttribute('aria-current', 'page')
  await expect(page.getByRole('article')).toHaveCount(3)
}
