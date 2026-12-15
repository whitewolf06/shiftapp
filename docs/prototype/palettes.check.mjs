import { expect } from '@playwright/test'
import assert from 'node:assert/strict'
import { pathToFileURL } from 'node:url'

export async function checkPalettes(page, root) {
  const options = ['blue', 'green', 'orange', 'coast']
  const gallery = page.locator('dialog[open]')
  const samples = gallery.locator('article')
  const open = () => page.getByRole('button', { name: 'Сравнить палитры' }).click()
  const change = label => gallery.locator('.controls').getByRole('button', { name: label, exact: true }).click()
  const screenshot = async file => {
    await page.mouse.move(0, 0)
    await page.evaluate(() => document.fonts.ready)
    await page.screenshot({ path: root + file + '.png', animations: 'disabled' })
    console.log('OK', file)
  }
  await page.setViewportSize({ width: 1550, height: 636 })
  await page.goto(pathToFileURL(root + 'Palettes.html').href)
  await expect(samples).toHaveCount(4)
  await screenshot('palettes')
  await change('Работа')
  await screenshot('palettes-work')
  await change('Светлая тема')
  await screenshot('palettes-light')
  await change('Игра')
  await screenshot('palettes-game-light')
  await change('Тёмная тема')

  for (const width of [1366, 1220, 800, 390]) {
    await page.setViewportSize({ width, height: 768 })
    assert(await gallery.evaluate(el => el.scrollWidth <= el.clientWidth + 1), 'Gallery width ' + width)
  }
  await page.setViewportSize({ width: 1220, height: 868 })
  for (const [index, id] of options.entries()) {
    if (!await gallery.isVisible()) await open()
    await samples.nth(index).locator('.select').click()
    await expect(gallery).toHaveCount(0)
    await expect(page.locator('html')).toHaveAttribute('data-palette', id)
    await expect(page.locator('.banner')).toContainText('Рабочий режим')
    await screenshot('overview-' + id)
    const applied = await page.evaluate(() => {
      const button = getComputedStyle(document.querySelector('.banner .wl-btn'))
      const nav = getComputedStyle(document.querySelector('.nav.active'))
      return { button: button.backgroundColor, nav: nav.color }
    })
    assert.equal(applied.button, applied.nav)
    await page.locator('.banner .wl-btn').hover()
    const hover = await page.locator('.banner .wl-btn').evaluate(el => getComputedStyle(el).backgroundColor)
    assert.notEqual(hover, 'rgb(207, 202, 255)')
    console.log(id, applied)
  }
  await page.getByRole('button', { name: 'Меню в трее' }).click()
  await open()
  await page.keyboard.press('Escape')
  await expect(gallery).toHaveCount(0)
  await expect(page.locator('dialog[aria-labelledby="palette-title"]')).toHaveCount(0)
  await expect(page.locator('.workspace .popup .chosen')).toHaveText('Работа')
  await open()
  await samples.nth(0).locator('.select').click()
  await expect(page.locator('.workspace .popup .chosen')).toHaveText('Работа')
  await expect(page.locator('html')).toHaveAttribute('data-palette', 'blue')
  console.log('Verified palette changes and tray mode isolation')
}
