import assert from 'node:assert/strict'
import { mkdirSync, readFileSync } from 'node:fs'
import process from 'node:process'
import { chromium, expect } from '@playwright/test'
import { checkAgents, checkAgentsOnly } from './agents.mjs'
import { checkApplications } from './applications.mjs'
import { checkDiagnostics } from './diagnostics.mjs'
import { checkDocker } from './docker.mjs'
import { checkGroup, openGroupTab } from './group.mjs'
import { installTestClient } from './mock.mjs'
import { checkPolicies } from './policies.mjs'
import { checkServers } from './servers.mjs'

async function verifyPanel() {
  const output = '../../target/panel/'
  mkdirSync(output, { recursive: true })
  const browser = await chromium.launch({ headless: true, args: ['--disable-lcd-text'] })
  try {
    const errors = []
    const page = await browser.newPage({ viewport: { width: 1144, height: 808 }, reducedMotion: 'reduce' })
    page.setDefaultTimeout(5000)
    page.on('pageerror', e => errors.push(e.message))
    page.on('console', msg => { if (msg.type() === 'error') errors.push(msg.text().slice(0, 140)) })
    await page.route('**/*', route => {
      const url = new URL(route.request().url())
      if (url.origin === 'http://panel.test' && /^\/(?:index\.html|assets\/[\w.-]+)$/.test(url.pathname))
        return route.fulfill({ path: `dist${ url.pathname}` })
      errors.push(`Unexpected request ${ url.href}`)
      return route.abort()
    })
    const manifest = readFileSync('../../crates/shift-core/Cargo.toml', 'utf8')
    const version = manifest.match(/^version\s*=\s*"([^"]+)"/m)?.[1]
    assert.ok(version)
    await page.addInitScript(installTestClient, version)
    await page.goto('http://panel.test/index.html')
    const button = name => page.getByRole('button', { name, exact: true }).first()
    const check = name => page.getByRole('checkbox', { name: `Выбрать ${ name}`, exact: true })
    const capture = async name => {
      const badge = page.getByTestId('core-version')
      await expect(badge).toHaveText(`v${version}`)
      await expect(badge).toBeInViewport({ ratio: 1 })
      await page.mouse.move(0, 0)
      await page.evaluate(() => document.fonts.ready)
      const clipping = await page.evaluate(() => [...document.querySelectorAll('.listing, main, .grid, aside, .toolbar, .diagnostics .surface, .servers article, .modes, .mode, .metric .label, .metric .value, .drive')]
        .filter(el => el.scrollWidth > el.clientWidth + 1).map(el => el.className))
      assert.deepEqual(clipping, [])
      await page.screenshot({ path: `${output + name  }.png` })
    }
    await page.waitForFunction(() => window.fixture.actions.includes('loaded'))
    assert.deepEqual(await page.evaluate(() => window.fixture.actions.filter(k => k !== 'status')),
      ['painted', 'loaded'])
    assert.equal(await page.evaluate(() => document.fonts.check('14px "Legato Sans Core"')), true)
    await page.evaluate(() => {
      Object.defineProperty(document, 'hidden', { configurable: true, value: true })
      document.dispatchEvent(new Event('visibilitychange'))
    })
    const callsBefore = await page.evaluate(() => window.fixture.actions.length)
    await page.waitForTimeout(1100)
    assert.equal(await page.evaluate(() => window.fixture.actions.length), callsBefore)
    const sizes = await page.evaluate(() => {
      Reflect.deleteProperty(document, 'hidden')
      document.dispatchEvent(new Event('visibilitychange'))
      for (let i = 0; i < 30; i++)
        window.dispatchEvent(new Event('resize'))
      return window.fixture.sizes
    })
    assert.equal(await page.evaluate(() => window.fixture.actions.length), callsBefore + 1)
    await page.waitForFunction(n => window.fixture.sizes === n + 1, sizes)
    await openGroupTab(page, 'projects')
    await expect(check('Проект не определён')).toBeDisabled()
    assert.equal(await page.evaluate(() => window.fixture.actions.filter(k => k === 'projects').length), 1)
    await check('whiteui').first().click()
    await page.getByTestId('expand-8124').click()
    assert.equal(await page.getByTestId('process-9912').evaluate(el => el.tagName), 'LABEL')
    await page.getByTestId('process-9912').click()
    await check('whitelife').click()
    await expect(page.getByText('Авто', { exact: true })).toHaveCount(1)
    await capture('projects')
    await page.getByTestId('apply').click()
    await expect(page.getByTestId('game')).toHaveAccessibleName('Включить игровой режим')
    assert.deepEqual(await page.evaluate(() => window.fixture.state.members.map(m => m.pid)), [8124, 9021, 9022])
    assert.equal(await page.evaluate(() => window.fixture.state.members[0].creation), '133456789012348124')
    assert.deepEqual(await page.evaluate(() => window.fixture.state.watch), ['C:\\Example\\whitelife'])
    await page.waitForFunction(() => window.fixture.actions.filter(kind => kind === 'status').length >= 13, null, { timeout: 20_000 })
    await expect(page.locator('html')).toHaveAttribute('data-mode', 'work')
    await expect(page.getByTestId('work')).toHaveAttribute('aria-pressed', 'true')
    await expect(page.locator('main .mode')).toHaveCount(2)
    await expect(page.locator('main .metric')).toHaveCount(3)
    const disk = page.getByTestId('metric-disk')
    const details = page.getByTestId('drive-details')
    await expect(disk.locator('.value')).toContainText('%')
    await expect(details).toContainText('0,84 мс')
    await expect(details).toContainText('1,2 мс')
    await expect(details).toContainText('0,18')
    await expect(page.locator('main .table-shell')).toHaveCount(0)
    await capture('overview')
    await page.getByTestId('game').click()
    await expect(page.getByText('Приоритет снижен · 3 процесса')).toBeVisible()
    await expect(page.getByTestId('game')).toHaveAttribute('aria-pressed', 'true')
    await expect(page.locator('html')).toHaveAttribute('data-mode', 'game')
    await expect(page.getByTestId('work')).toBeEnabled()
    await capture('game')
    await expect(disk.locator('.value')).toContainText('%')
    await page.evaluate(() => {
      const sample = window.fixture.state.agents.guard.sample
      window.fixture.originalDisk = sample.disk
      sample.disk = null
    })
    await expect(disk.locator('.value')).toHaveText('—')
    await expect(disk.locator('circle')).toHaveCount(0)
    await expect(details).toContainText('Пока нет показаний')
    await page.evaluate(() => {
      window.fixture.state.agents.guard.sample.disk = { busy: 0, queue: 0, read_ms: null, write_ms: 0 }
    })
    await expect(disk.locator('.value')).toHaveText('0%')
    await expect(details).toContainText('Чтение —')
    await expect(details).toContainText('Запись 0 мс')
    await expect(disk.locator('svg g path[stroke="var(--chart)"]')).toHaveCount(2)
    await page.evaluate(() => { window.fixture.state.agents.guard.sample.disk = window.fixture.originalDisk })
    await button('Проверить фон').click()
    const outside = page.locator('.outside')
    await expect(outside).toContainText('Отдельная рабочая копия')
    await expect(outside).toContainText('Запущен после перехода')
    await expect(outside).toContainText('14,7%')
    assert.equal(await page.evaluate(() => window.fixture.state.diagnostics.recording), false)
    await outside.scrollIntoViewIfNeeded()
    await capture('background')
    await button('Найти whiteui в проектах').click()
    await expect(page.getByRole('textbox', { name: 'Поиск по проектам' })).toHaveValue('whiteui')
    await page.getByTestId('overview').click()
    // A build was picked up while the overview was open. Opening Projects should
    // refresh its inventory without the user having to request a new sample.
    await page.evaluate(() => {
      const { state, list } = window.fixture
      const job = { pid: 9333, creation: '133456789012349333' }
      state.members.push(job)
      state.pending_count++
      state.automatic = 1
      list[1].members.push({ ...list[1].members[0], ...job, eligible: false, ports: [] })
    })
    await expect(page.getByText(/Подхвачено автоматически · 1/)).toBeVisible()
    await openGroupTab(page, 'projects')
    await expect(check('whitelife')).toBeDisabled()
    await page.getByTestId('expand-9021').click()
    await expect(check('PID 9333')).toBeChecked()
    await expect(check('PID 9333')).toBeDisabled()
    await page.evaluate(() => {
      const { state, list } = window.fixture
      state.members.pop()
      state.pending_count--
      state.automatic = 0
      list[1].members.pop()
    })
    await expect(check('PID 9333')).toHaveCount(0)
    await button('Вернуться к работе').click()
    await expect(check('whitelife')).toBeEnabled()
    const search = page.getByRole('textbox').first()
    await search.fill('8081')
    await expect(check('PID 5678')).toBeDisabled()
    await expect(check('PID 8124')).toHaveCount(0)
    await search.fill('8124')
    await expect(check('PID 8124')).toBeChecked()
    await page.evaluate(() => { window.fixture.list[0].members[0].creation = '133456789012348125' })
    await button('Обновить список проектов').click()
    await expect(check('PID 8124')).not.toBeChecked()
    await expect(page.getByTestId('apply')).toBeDisabled()
    await button('Убрать из группы').click()
    await page.getByTestId('apply').click()
    await expect(page.getByTestId('game')).toBeVisible()
    assert.deepEqual(await page.evaluate(() => window.fixture.state.members.map(m => m.pid)), [9021, 9022])
    await page.getByTestId('automation').click()
    await button('Выбрать файл').click()
    const auto = page.getByRole('switch', { name: 'Переключать автоматически' })
    await auto.click()
    await button('Сохранить правила').click()
    await expect(button('Сохранить правила')).toBeDisabled()
    await page.getByTestId('overview').click()
    await page.getByTestId('automation').click()
    await expect(auto).toBeChecked()
    await expect(page.getByText('Racer.exe', { exact: true })).toBeVisible()
    await expect(page.getByRole('switch', { name: /при входе в Windows/ })).toBeDisabled()
    await capture('automation')
    const protection = page.getByTestId('protection')
    await protection.scrollIntoViewIfNeeded()
    await protection.getByText('Спросить', { exact: true }).click()
    await expect(protection).toContainText('Без ответа лимит не включится')
    const hotkey = protection.getByRole('switch', { name: 'Сброс по горячей клавише' })
    await hotkey.click()
    await expect(hotkey).not.toBeChecked()
    await hotkey.click()
    await expect(hotkey).toBeChecked()
    const telemetry = protection.getByRole('switch', { name: 'Сохранять замеры до и после сброса' })
    await telemetry.click()
    await expect(protection).toContainText('останется только сводка')
    await telemetry.click()
    await expect(telemetry).toBeChecked()
    await protection.getByText('Авто', { exact: true }).click()
    await expect(protection).toContainText('снизим нагрузку и покажем результат')
    await capture('relief')
    await protection.getByRole('button', { name: 'Снизить нагрузку' }).click()
    await expect(protection).toContainText('Новые тяжёлые заявки отложены')
    await page.getByTestId('overview').click()
    await page.getByRole('button', { name: 'Ручной сброс' }).click()
    const manual = page.getByTestId('guard')
    await expect(manual).toContainText('Ручной сброс активен')
    await expect(manual).toContainText('Без лимита CPU')
    await manual.getByRole('button', { name: 'Отменить сброс' }).click()
    await expect(manual.getByRole('status')).toHaveText('Наблюдение')
    await manual.locator('summary').click()
    await expect(manual.locator('article')).toContainText('Сброс отменён · 4 с')
    await page.getByTestId('automation').click()
    await expect(protection.getByRole('button', { name: 'Снизить нагрузку' })).toBeVisible()
    await checkAgents(page, capture)
    await checkDiagnostics(page, button, capture)
    await button('Светлая тема').click()
    await button('Тёмная тема').waitFor()
    await page.setViewportSize({ width: 820, height: 540 })
    await capture('light-narrow')
    await expect(page.locator('.metric').last()).toBeInViewport({ ratio: 1 })
    await expect(details).toBeInViewport({ ratio: 1 })
    await details.getByRole('button', { name: 'Перегрузки' }).click()
    await expect(page.getByTestId('guard')).toBeVisible()
    await expect(page.getByText('Подключение по MCP')).toBeVisible()
    await capture('agents-narrow')
    await expect(page.locator('aside .state')).toBeInViewport({ ratio: 1 })
    await openGroupTab(page, 'projects')
    await capture('projects-narrow')
    await button('Сбросить').click()
    await page.getByTestId('apply').click()
    await page.getByTestId('choose').waitFor()
    await checkAgentsOnly(page)
    await checkApplications(page, button, capture)
    await checkDocker(page, button, check, capture)
    await checkPolicies(page, button, capture)
    await checkServers(page, button, capture)
    await page.evaluate(() => { window.fixture.state.keys = null })
    await expect(page.getByRole('alert')).toContainText('ответ ядра')
    await expect(page.getByTestId('choose')).toBeDisabled()
    await page.evaluate(() => {
      window.fixture.state.keys = [true, true, true]
      window.fixture.state.page = 'projects'
      window.fixture.state.navigation++
    })
    await expect(page.getByRole('button', { name: 'Проекты', exact: true })).toHaveAttribute('aria-current', 'page')
    await button('Закрыть панель').click()
    const calls = await page.evaluate(() => window.fixture.actions)
    assert.ok(calls.includes('close') && calls.includes('servers') && !calls.includes('review'))
    await page.goto('http://panel.test/index.html?group')
    await page.waitForFunction(() => window.fixture.actions.includes('loaded'))
    await checkGroup(page)
    await page.goto('http://panel.test/index.html?new#failed')
    await page.waitForFunction(() => window.fixture.actions.includes('loaded'))
    assert.equal(await page.evaluate(() => window.fixture.actions.includes('projects')), false)
    await openGroupTab(page, 'projects')
    await expect(page.getByRole('status')).toContainText('Ошибка чтения списка')
    assert.deepEqual(errors, [])
  }
  finally {
    await browser.close()
  }
}

verifyPanel().catch((error) => {
  console.error(error)
  process.exitCode = 1
})
