import assert from 'node:assert/strict'
import { expect } from '@playwright/test'
import { openGroupTab } from './group.mjs'

export async function checkPolicies(page, button, capture) {
  const project = 'C:\\Example\\whiteui'
  const name = 'storefront-api-1'
  const visit = key => ['projects', 'docker'].includes(key) ? openGroupTab(page, key) : page.getByTestId(key).click()
  const policy = scope => page.getByTestId(`rule-${scope}`)
  const keep = page.getByRole('checkbox', { name: `Оставить ${name}` })
  const skip = page.getByRole('checkbox', { name: `Исключить ${project}` })
  const options = () => page.evaluate(() => window.fixture.state.policies)
  await page.evaluate(() => { window.fixture.state.automation.isolated = false })
  await visit('projects')
  await policy('node').click()
  await skip.click()
  await expect(skip).toBeChecked()
  await expect(page.getByRole('checkbox', { name: /Исключить D:/ })).not.toBeChecked()
  await expect(page.getByTestId('apply')).toHaveCount(0)
  await capture('node-rule')
  await visit('docker')
  await policy('docker').click()
  await keep.click()
  await expect(keep).toBeChecked()
  await expect(page.getByText('На паузу при входе · 3')).toBeVisible()
  await expect(page.getByTestId('group-pause')).toHaveCount(0)
  await capture('docker-rule')
  assert.deepEqual(await options(), {
    node: { enabled: true, except: [project] },
    docker: { enabled: true, except: [name] },
  })
  await page.evaluate(() => { window.fixture.containers[0].id = 'c'.repeat(64) })
  await button('Обновить контейнеры').click()
  await expect(keep).toBeChecked()
  await visit('overview')
  await capture('rules-work')
  await visit('game')
  await expect(page.getByText('Docker на паузе · 3')).toBeVisible()
  await capture('rules-game')
  await visit('docker')
  await expect(page.getByText('На паузе ShiftApp · 3')).toBeVisible()
  await expect(keep).toBeDisabled()
  await button('Вернуться к работе').click()
  await expect(keep).toBeEnabled()
  await page.evaluate(() => { window.fixture.offline = true })
  await button('Обновить контейнеры').click()
  await expect(keep).toHaveCount(0)
  await page.locator('details summary').click()
  await page.getByTitle(`Убрать из исключений · ${name}`).click()
  await policy('docker').click()
  await visit('projects')
  await expect(skip).toBeChecked()
  await policy('node').click()
  await expect(page.getByTestId('apply')).toBeVisible()
  assert.deepEqual(await options(), {
    node: { enabled: false, except: [project] },
    docker: { enabled: false, except: [] },
  })
  await visit('overview')
  await expect(page.getByTestId('choose')).toBeVisible()
}
