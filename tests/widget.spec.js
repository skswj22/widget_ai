import { expect, test } from '@playwright/test'

const now = 1798510000
const limit = (used, seconds = 16320) => ({ used, reset_at: now + seconds })
const snapshot = {
  revision: 1,
  readings: [
    { tool: 'codex', email: 'abc***@example.com', plan: 'Plus', five: limit(34), week: limit(18, 273600), tokens: { today: 13625566, week: 65885577 } },
    { tool: 'claude', email: 'def***@example.com', plan: 'Team', five: limit(0), week: null, tokens: { today: 97029, week: 57056330 } },
    { tool: 'agy', email: 'ghi***@example.com', five: limit(99.6), week: limit(0.4) }
  ]
}

test.beforeEach(async ({ page }) => {
  await page.goto('/')
  await page.evaluate(async ({ snapshot, now }) => {
    const { render } = await import('/src/view.js')
    const root = document.querySelector('#widget')
    function show(tool) {
      render(root, snapshot, tool, now, show)
    }
    show(null)
  }, { snapshot, now })
})

test('summary_matches_a', async ({ page }) => {
  const cards = page.locator('.card')
  await expect(cards).toHaveCount(3)
  expect(await page.locator('img').evaluateAll(images => images.map(img => img.alt))).toEqual(['Codex', 'Claude', 'Antigravity'])
  await expect(cards.first()).toHaveCSS('padding', '9px')
  await expect(cards.first().locator('small')).toHaveCSS('font-size', '11px')
  await expect(cards.first().locator('small')).toContainText('Plus')
  await expect(cards.first().locator('small')).toContainText('↻ 4시간 32분 / 3일 4시간')
  await expect(cards.nth(1).locator('small')).toContainText('↻ 4시간 32분 / —')
  await expect(cards.first().locator('i').first()).toHaveCSS('mask-size', '10% 100%')
  await expect(cards.first().locator('i').first()).toHaveCSS('--v', '34%')
  await expect(cards.nth(1)).toContainText('0%')
  await expect(cards.nth(1)).toContainText('—')
  await expect(cards.nth(2).locator('b')).toHaveText(['100%', '0%'])
  for (const width of [454, 360]) {
    await page.setViewportSize({ width, height: 480 })
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(width)
    // The number next to a bar must not change where the bar starts or ends.
    const bars = await cards.evaluateAll(all => all.map(card => [...card.querySelectorAll('i')].map(bar => {
      const { left, right } = bar.getBoundingClientRect()
      return [left, right]
    })))
    expect(bars[1]).toEqual(bars[0])
    expect(bars[2]).toEqual(bars[0])
  }
})

test('detail_and_back', async ({ page }) => {
  await page.getByRole('button', { name: 'Codex 상세 보기' }).click()
  await expect(page.locator('.panel i').first()).toHaveCSS('mask-size', '5% 100%')
  await expect(page.locator('.panel small')).toHaveCount(2)
  await expect(page.locator('header')).toContainText('abc***@example.com')
  await expect(page.locator('.tokens .row')).toHaveText(['오늘13,625,566', '주간65,885,577'])
  await expect(page.locator('.tokens')).toContainText('13,625,566')
  await expect(page.locator('.tokens')).toContainText('65,885,577')
  await page.keyboard.press('Escape')
  await expect(page.getByRole('button', { name: 'Codex 상세 보기' })).toBeFocused()
  await page.getByRole('button', { name: 'Antigravity 상세 보기' }).press('Enter')
  await expect(page.locator('header em')).toHaveCount(0)
  await expect(page.locator('.tokens')).toHaveCount(0)
  await page.getByRole('button', { name: '뒤로' }).click()
  await expect(page.locator('.card')).toHaveCount(3)
})

test.describe('app window', () => {
  const calls = page => page.evaluate(() => window.calls.map(([cmd]) => cmd))

  async function open(page, label) {
    await page.addInitScript(({ snapshot, label }) => {
      window.calls = []
      window.__TAURI_INTERNALS__ = {
        metadata: { currentWindow: { label }, currentWebview: { label, windowLabel: label } },
        transformCallback: () => 1,
        invoke: async (cmd, args) => {
          window.calls.push([cmd, args])
          return cmd === 'snapshot' ? snapshot : null
        }
      }
    }, { snapshot, label })
    await page.goto('/')
    await expect(page.locator('.card')).toHaveCount(3)
  }

  test('popup_escape', async ({ page }) => {
    await open(page, 'popup')
    await page.getByRole('button', { name: 'Codex 상세 보기' }).click()
    await page.keyboard.press('Escape')
    await expect(page.locator('.card')).toHaveCount(3)
    expect(await calls(page)).not.toContain('close_popup')
    await page.keyboard.press('Escape')
    expect(await calls(page)).toContain('close_popup')
  })

  test('drag_is_not_click', async ({ page }) => {
    await open(page, 'widget')
    const box = await page.locator('.card').first().boundingBox()
    await page.mouse.move(box.x + 60, box.y + 10)
    await page.mouse.down()
    await page.mouse.move(box.x + 62, box.y + 10)
    expect(await calls(page)).not.toContain('plugin:window|start_dragging')
    await page.mouse.move(box.x + 90, box.y + 10)
    expect(await calls(page)).toContain('plugin:window|start_dragging')
    await page.keyboard.press('Escape')
    expect(await calls(page)).not.toContain('close_popup')
  })
})
