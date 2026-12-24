import assert from 'node:assert/strict'
import { expect } from '@playwright/test'
import { openGroupTab } from './group.mjs'

export async function checkServers(page, button, capture) {
  const refresh = button('Обновить список серверов')
  const finish = button('Завершить PID 8124')
  const goFromTray = () => page.evaluate(() => {
    window.fixture.state.page = 'servers'
    window.fixture.state.navigation++
  })
  await openGroupTab(page, 'servers')
  await expect(page.getByRole('button', { name: 'Забытые серверы', exact: true })).toHaveAttribute('aria-current', 'page')
  await expect(finish).toBeEnabled()
  await expect(page.getByRole('article')).toHaveCount(3)
  await expect(button('Завершить PID 2391')).toHaveCount(0)
  await expect(page.getByText('Папка проекта неизвестна')).toBeVisible()
  await expect(page.getByText('22,6 ГБ')).toBeVisible()
  const light = page.getByRole('button', { name: 'Светлая тема', exact: true })
  if (!await light.count())
    await button('Тёмная тема').click()
  await expect(light).toBeVisible()
  await capture('servers')
  await light.click()
  await page.setViewportSize({ width: 820, height: 540 })
  await capture('servers-narrow')
  await page.setViewportSize({ width: 1144, height: 808 })
  assert.equal(await page.evaluate(() => window.fixture.scan), 1)
  await finish.click()
  await expect(page.getByText('Завершение отменено.')).toBeVisible()
  assert.deepEqual(await page.evaluate(() => window.fixture.lastQuestion),
    { kind: 'confirmserver', scan: 1, pid: 8124, creation: '133456789012348124' })
  await expect(page.getByRole('article')).toHaveCount(3)
  await page.evaluate(() => { window.fixture.state.active = true })
  await expect(page.getByText(/Чтобы завершить сервер/)).toBeVisible()
  await expect(finish).toHaveCount(0)
  await page.evaluate(() => {
    window.fixture.state.active = false
    window.fixture.readOnly = true
  })
  await goFromTray()
  await expect(page.getByText(/В тестовом режиме/)).toBeVisible()
  await expect(finish).toHaveCount(0)
  await page.evaluate(() => {
    window.fixture.readOnly = false
    window.fixture.serverError = 'Ошибка чтения портов'
  })
  await refresh.click()
  await expect(page.getByRole('alert')).toContainText('Ошибка чтения портов')
  await expect(page.getByRole('article')).toHaveCount(0)
  await page.evaluate(() => {
    window.fixture.serverError = ''
    window.fixture.approved = true
  })
  await refresh.click()
  await finish.click()
  await expect(page.getByText('Процесс с PID 8124 завершён.')).toBeVisible()
  await expect(page.getByRole('article')).toHaveCount(2)
  await expect(finish).toHaveCount(0)
  await page.evaluate(() => { window.fixture.servers.length = 0 })
  await button('Обзор').click()
  await goFromTray()
  await expect(page.getByText(/Серверов с признаками простоя не нашли/)).toBeVisible()
  await button('Обзор').click()
}
