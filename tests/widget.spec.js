import { expect, test } from '@playwright/test'
import { readFileSync } from 'node:fs'

const now = 1798510000
const limit = (used, seconds = 16320) => ({ used, reset_at: now + seconds })
const snapshot = {
  revision: 1,
  readings: [
    { tool: 'codex', email: 'abc***@example.com', plan: 'Plus', five: limit(34), week: limit(18, 273600), tokens: [0, 0, 0, 0, 0, 75308643, 12345678] },
    { tool: 'claude', email: 'def***@example.com', plan: 'Team', five: limit(0), week: null, tokens: [76497532, 0, 0, 0, 0, 0, 45678] },
    { tool: 'agy', email: 'ghi***@example.com', five: limit(99.6), week: limit(0.4), tokens: [0, 0, 0, 20000000, 0, 0, 3456789] }
  ]
}

// The days are named in local time.
test.use({ timezoneId: 'Asia/Seoul' })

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
  await expect(page.locator('.tokens .row')).toHaveText(['오늘12,345,678', '주간87,654,321'])
  await expect(page.locator('.tokens')).toContainText('12,345,678')
  await expect(page.locator('.tokens')).toContainText('87,654,321')
  await page.keyboard.press('Escape')
  await expect(page.getByRole('button', { name: 'Codex 상세 보기' })).toBeFocused()
  await page.getByRole('button', { name: 'Antigravity 상세 보기' }).press('Enter')
  await expect(page.locator('header em')).toHaveCount(0)
  await expect(page.locator('.tokens .row')).toHaveText(['오늘3,456,789', '주간23,456,789'])
  await page.getByRole('button', { name: '뒤로' }).click()
  await expect(page.locator('.card')).toHaveCount(3)
})

const reading = (values = {}) => ({ ...snapshot.readings[0], checked_at: now, failed: false, ...values })
const draw = (page, item, selected = null, theme = 'dark') => page.evaluate(async ({ item, selected, now, theme }) => {
  const { render } = await import('/src/view.js')
  document.documentElement.dataset.theme = theme
  render(document.querySelector('#widget'), { revision: 1, readings: [item] }, selected, now, () => {})
}, { item, selected, now, theme })

test('checked_line', async ({ page }) => {
  const line = async values => {
    await draw(page, reading(values), 'codex')
    await expect(page.locator('main > :last-child')).toHaveClass('checked')
    return page.locator('.checked').textContent()
  }
  const empty = { five: null, week: null, failed: true }
  for (const [values, text] of [
    [{ checked_at: null }, '확인 중'],
    [{ checked_at: now - 59 }, '방금 확인'],
    [{ checked_at: now + 5 }, '방금 확인'],
    [{ checked_at: now - 60 }, '1분 전 확인'],
    [{ checked_at: now - 7200 }, '2시간 전 확인'],
    [{ checked_at: now - 86400 }, '1일 전 확인'],
    [{ checked_at: now - 180, failed: true }, '3분 전 확인'],
    [{ checked_at: now - 480, failed: true }, '조회 실패 · 8분 전 값'],
    [{ checked_at: now - 480, ...empty }, '조회 실패'],
    [{ checked_at: null, ...empty }, '조회 실패']
  ]) expect(await line(values)).toBe(text)
  // On the right, below the token card.
  const [card, note] = await Promise.all(['.tokens', '.checked'].map(name => page.locator(name).boundingBox()))
  expect(note.y).toBeGreaterThanOrEqual(card.y + card.height)
  await expect(page.locator('.checked')).toHaveCSS('text-align', 'right')
})

test('daily_chart', async ({ page }) => {
  const tokens = [9200000, 21400000, 0, 1, 31200000, 23660000, 8640000]
  const days = page.locator('.days li')
  const bars = page.locator('.days div')
  for (const [tool, theme, color] of [['codex', 'dark', 'rgb(255, 255, 255)'], ['codex', 'light', 'rgb(28, 28, 30)'], ['claude', 'dark', 'rgb(217, 119, 87)']]) {
    await draw(page, reading({ tool, tokens }), tool, theme)
    await expect(page.locator('.tokens .row')).toHaveText(['오늘8,640,000', '주간94,100,001'])
    // The day is read before its number, but stands below it.
    await expect(days).toHaveText(['수920만', '목2140만', '금0', '토1', '일3120만', '월2366만', '오늘864만'])
    expect(await days.evaluateAll(all => all.map(day => day.title))).toEqual(tokens.map(count => count.toLocaleString('ko-KR')))
    const boxes = await bars.evaluateAll(all => all.map(bar => bar.getBoundingClientRect().toJSON()))
    const heights = tokens.filter(Boolean).map(count => Math.max(2, count / 31200000 * 54))
    expect(boxes).toHaveLength(heights.length)
    heights.forEach((height, i) => expect(boxes[i].height).toBeCloseTo(height, 0))
    expect(new Set(boxes.map(box => box.bottom.toFixed(1))).size).toBe(1)
    for (const bar of await bars.all()) await expect(bar).toHaveCSS('background-color', color)
    const [day, count] = await days.last().locator('span').evaluateAll(all => all.map(node => node.getBoundingClientRect().toJSON()))
    expect(count.bottom).toBeLessThanOrEqual(boxes.at(-1).top)
    expect(day.top).toBeGreaterThanOrEqual(boxes.at(-1).bottom)
  }
})

test('daily_chart_edges', async ({ page }) => {
  await draw(page, reading({ tokens: Array(7).fill(0) }), 'codex')
  await expect(page.locator('.days li span:nth-child(2)')).toHaveText(Array(7).fill('0'))
  await expect(page.locator('.days div')).toHaveCount(0)
  await draw(page, reading({ tokens: null }), 'codex')
  await expect(page.locator('.tokens .row')).toHaveText(['오늘—', '주간—'])
  await expect(page.locator('.days')).toHaveCount(0)
  await draw(page, reading({ tokens: Array(7).fill(99994999) }), 'codex')
  for (const width of [454, 360]) {
    await page.setViewportSize({ width, height: 600 })
    const counts = await page.locator('.days li span:nth-child(2)').evaluateAll(all => all.map(node => {
      const range = document.createRange()
      range.selectNodeContents(node)
      const { left, right } = range.getBoundingClientRect()
      return { left, right, lines: range.getClientRects().length, text: node.textContent }
    }))
    expect(counts.map(count => count.text)).toEqual(Array(7).fill('9999만'))
    expect(counts.map(count => count.lines)).toEqual(Array(7).fill(1))
    for (let i = 1; i < 7; i++) expect(counts[i].left - counts[i - 1].right).toBeGreaterThan(3)
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(width)
  }
})

test('card_shows_failure', async ({ page }) => {
  const card = page.locator('.card')
  for (const width of [454, 360]) {
    await page.setViewportSize({ width, height: 480 })
    await draw(page, reading({ checked_at: now - 9000 }))
    await expect(card.locator('small span')).toHaveCount(0)
    await expect(card).toHaveAttribute('aria-label', 'Codex 상세 보기')
    const { height } = await card.boundingBox()
    for (const [values, text] of [[{}, '8분 전 값'], [{ five: null, week: null }, '조회 실패']]) {
      await draw(page, reading({ checked_at: now - 480, failed: true, ...values }))
      await expect(card.locator('small span')).toHaveText(text)
      await expect(card).toHaveAttribute('aria-label', 'Codex 상세 보기, ' + text)
      expect((await card.boundingBox()).height).toBe(height)
      expect((await card.locator('small span').boundingBox()).x).toBe((await card.locator('aside').boundingBox()).x)
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(width)
    }
  }
})

test('warning_colors', async ({ page }) => {
  const style = (item, name) => item.evaluate((node, name) => getComputedStyle(node)[name], name)
  for (const [theme, text, high, full] of [
    ['dark', 'rgb(255, 255, 255)', 'rgb(255, 179, 71)', 'rgb(255, 98, 110)'],
    ['light', 'rgb(28, 28, 30)', 'rgb(169, 76, 0)', 'rgb(201, 22, 60)']
  ]) {
    for (const [used, color, line] of [[80, text, 'none'], [80.4, high, 'dotted'], [90, high, 'dotted'], [90.1, full, 'solid'], [null, text, 'none']]) {
      const five = used === null ? null : limit(used)
      for (const [selected, place] of [[null, '.card b'], ['codex', '.limit b']]) {
        await draw(page, reading({ five }), selected, theme)
        const [number, week] = [page.locator(place).first(), page.locator(place).nth(1)]
        expect(await style(number, 'color'), `${theme} ${used}`).toBe(color)
        expect(await style(number, 'textDecorationLine')).toBe(line === 'none' ? 'none' : 'underline')
        if (line !== 'none') {
          expect(await style(number, 'textDecorationStyle')).toBe(line)
          expect(await style(number, 'textDecorationThickness')).toBe('1px')
          expect(await style(number, 'textUnderlineOffset')).toBe('2px')
        }
        expect(await style(week, 'color')).toBe(text)
        expect(await page.locator('i').first().evaluate(node => getComputedStyle(node).backgroundImage)).toContain(text)
      }
    }
  }
})

test.describe('app window', () => {
  const calls = page => page.evaluate(() => window.calls.map(([cmd]) => cmd))

  const picker = (first, theme, fast, autostart) => ({
    first,
    theme,
    fast,
    autostart,
    desktop: true,
    taskbar: true,
    pinned: false,
    tools: [
      { tool: 'claude', selected: true, installed: true },
      { tool: 'agy', selected: true, installed: true },
      { tool: 'codex', selected: false, installed: false }
    ]
  })

  async function open(page, label, first = false, { theme = 'dark', fast = false, autostart = false, update = null, readings = snapshot.readings, hold = false } = {}) {
    await page.addInitScript(({ snapshot, label, picker, hold }) => {
      const callbacks = []
      const handlers = {}
      window.calls = []
      const released = hold && new Promise(resolve => { window.release = resolve })
      // Like Tauri: a listener bound to no window hears events meant for every window.
      window.emit = (event, payload, to = label) => {
        if (!handlers[event]) return
        const { target, handler } = handlers[event]
        if (target.kind === 'Any' || target.label === to) callbacks[handler]({ event, payload })
      }
      window.__TAURI_INTERNALS__ = {
        metadata: { currentWindow: { label }, currentWebview: { label, windowLabel: label } },
        transformCallback: callback => callbacks.push(callback) - 1,
        invoke: async (cmd, args) => {
          window.calls.push([cmd, args])
          if (cmd === 'plugin:event|listen') handlers[args.event] = args
          if (cmd === 'picker') await released
          if (['refresh', 'set_fast', 'set_autostart', 'check_update', 'install_update'].includes(cmd)) return new Promise((resolve, reject) => { [window.answer, window.refuse] = [resolve, reject] })
          return { snapshot, picker }[cmd] ?? null
        }
      }
    }, { snapshot: { ...snapshot, readings }, label, picker: { ...picker(first, theme, fast, autostart), update }, hold })
    await page.goto('/')
    if (hold || !readings.length) return
    await expect(page.locator(first && label === 'widget' ? '.tool' : '.card')).toHaveCount(3)
  }

  const order = page => page.locator('.tool').evaluateAll(rows => rows.map(row => row.dataset.tool))
  const chosen = page => page.evaluate(() => window.calls.filter(([cmd]) => cmd === 'choose_tools').map(([, args]) => args.tools))

  async function press(page, tool) {
    const box = await page.locator(`.tool[data-tool=${tool}] .name`).boundingBox()
    const [x, y] = [box.x + 5, box.y + 5]
    await page.mouse.move(x, y)
    await page.mouse.down()
    return [x, y]
  }

  test('first_run_picks_tools', async ({ page }) => {
    await open(page, 'widget', true)
    await expect(page.locator('.card')).toHaveCount(0)
    await expect(page.getByRole('checkbox')).toHaveCount(3)
    await expect(page.getByRole('checkbox', { name: 'Claude' })).toBeChecked()
    await expect(page.getByRole('checkbox', { name: 'Codex' })).not.toBeChecked()
    await expect(page.locator('.tool')).toContainText(['Claude', 'Antigravity', '설치되지 않음'])
    const { version } = JSON.parse(readFileSync('src-tauri/tauri.conf.json', 'utf8'))
    await page.getByRole('button', { name: `GitHub 저장소 열기, v${version}` }).click()
    expect(await calls(page)).toContain('open_repo')
    await expect(page.locator('.tool')).toHaveCount(3)
    await page.keyboard.press('Escape')
    await expect(page.locator('.tool')).toHaveCount(3)
    await page.getByRole('button', { name: '완료' }).click()
    await expect(page.locator('.card')).toHaveCount(3)
    expect(await chosen(page)).toEqual([['claude', 'agy']])
  })

  // Boxes can line up while the letters in them sit lower, so this measures what is drawn. Less than 1px off is fine.
  test('settings_line_up', async ({ page }) => {
    await open(page, 'widget', true)
    const shot = 'data:image/png;base64,' + (await page.screenshot()).toString('base64')
    const off = await page.evaluate(async shot => {
      const image = new Image()
      image.src = shot
      await image.decode()
      const canvas = document.createElement('canvas').getContext('2d')
      canvas.canvas.width = image.width
      canvas.canvas.height = image.height
      canvas.drawImage(image, 0, 0)
      const box = part => document.querySelector(part).getBoundingClientRect()
      const middle = ({ top, height }) => top + height / 2
      return [['.repo img', '.done'], ['.repo span', '.done'], ['.theme img', '.done'], ['.link div', '.link'], ['.link input', '.link'], ['.check img', '.done'], ['.grip', '.tool'], ['.name', '.tool']].map(([part, line]) => {
        const { left, right, top, bottom } = box(part)
        const [x, y] = [Math.floor(left), Math.floor(top) - 4]
        const [width, height] = [Math.ceil(right) - x, Math.ceil(bottom) + 4 - y]
        const { data } = canvas.getImageData(x, y, width, height)
        const drawn = [...Array(height).keys()].filter(row => [...Array(width).keys()].some(column => data[(row * width + column) * 4] > 90))
        return Math.abs(y + (drawn[0] + drawn.at(-1) + 1) / 2 - middle(box(line)))
      })
    }, shot)
    expect(off.map(Math.floor), off.join()).toEqual([0, 0, 0, 0, 0, 0, 0, 0])
  })

  const dot = page => page.locator('.bar .new')

  for (const label of ['widget', 'popup']) {
    test('new_version_shows_in_' + label, async ({ page }) => {
      await open(page, label)
      await expect(dot(page)).toHaveCount(0)
      await page.evaluate(() => window.emit('update-found', '9.1.0'))
      await expect(dot(page)).toHaveAttribute('aria-label', '설정, 새 버전 있음')
      await page.evaluate(() => window.emit('update-found', null))
      await expect(dot(page)).toHaveCount(0)
    })
  }

  test('update_check', async ({ page }) => {
    await open(page, 'widget', true)
    const check = page.getByRole('button', { name: '업데이트 확인' })
    const card = page.locator('.link.new')
    await expect(card).toHaveCount(0)
    await check.click()
    await expect(check).toBeDisabled()
    await expect(page.locator('.check')).toHaveText('확인 중')
    await page.evaluate(() => window.answer(null))
    await expect(page.locator('.check')).toHaveText('최신 버전')
    await check.click()
    await page.evaluate(() => window.refuse())
    await expect(page.locator('.check')).toHaveText('확인 실패')
    // Finding one must not undo an order that is not saved yet.
    await page.locator('.tool').first().press('ArrowDown')
    await check.click()
    await page.evaluate(() => { window.emit('update-found', '9.1.0'); window.answer('9.1.0') })
    await expect(card).toContainText('새 버전 9.1.0')
    await expect(page.locator('.check')).toBeHidden()
    expect(await order(page)).toEqual(['agy', 'claude', 'codex'])
  })

  test('update_install', async ({ page }) => {
    await open(page, 'widget', true, { update: '9.1.0' })
    const card = page.locator('.link.new')
    const install = card.getByRole('button', { name: '설치' })
    const height = (await card.boundingBox()).height
    await install.click()
    await expect(card).toContainText('9.1.0 설치 중')
    await expect(install).toBeHidden()
    // The daily check may answer meanwhile.
    await page.evaluate(() => window.emit('update-found', '9.1.0'))
    await expect(card).toContainText('9.1.0 설치 중')
    expect((await card.boundingBox()).height).toBe(height)
    await page.evaluate(() => window.refuse())
    await expect(card).toContainText('9.1.0 설치 실패')
    await install.click()
    expect((await calls(page)).filter(cmd => cmd === 'install_update')).toHaveLength(2)
  })

  const theme = page => page.evaluate(() => document.documentElement.dataset.theme)

  test('theme_applies_everywhere', async ({ page }) => {
    await open(page, 'widget', true, { theme: 'light' })
    const [light, dark] = ['라이트 모드', '다크 모드'].map(name => page.getByRole('button', { name }))
    expect(await theme(page)).toBe('light')
    await expect(light).toHaveAttribute('aria-pressed', 'true')
    await page.locator('.tool[data-tool=agy]').press('ArrowUp')
    await dark.click()
    expect(await page.evaluate(() => window.calls.at(-1))).toEqual(['set_theme', { theme: 'dark' }])
    await page.evaluate(() => window.emit('theme-changed', 'dark'))
    expect(await theme(page)).toBe('dark')
    await expect(dark).toHaveAttribute('aria-pressed', 'true')
    await expect(light).toHaveAttribute('aria-pressed', 'false')
    expect(await order(page)).toEqual(['agy', 'claude', 'codex'])
  })

  test('theme_reaches_popup', async ({ page }) => {
    await open(page, 'popup')
    expect(await theme(page)).toBe('dark')
    await page.evaluate(() => window.emit('theme-changed', 'light'))
    expect(await theme(page)).toBe('light')
    await expect(page.locator('main')).toHaveCSS('background-color', 'rgb(242, 242, 247)')
  })

  test('theme_before_first_paint', async ({ page }) => {
    await open(page, 'widget', false, { theme: 'light', hold: true })
    await page.waitForFunction(() => window.calls.some(([cmd]) => cmd === 'picker'))
    await page.evaluate(snapshot => window.emit('usage-changed', snapshot), snapshot)
    await expect(page.locator('.card, .bar')).toHaveCount(0)
    await expect(page.locator('main')).toBeHidden()
    await page.evaluate(() => window.release())
    await expect(page.locator('.card')).toHaveCount(3)
    expect(await theme(page)).toBe('light')
  })

  test('empty_window_keeps_size', async ({ page }) => {
    await open(page, 'popup', true, { readings: [] })
    await page.waitForFunction(() => window.calls.some(([cmd]) => cmd === 'snapshot'))
    await page.evaluate(() => window.emit('usage-changed', { revision: 2, readings: [] }))
    expect(await calls(page)).not.toContain('plugin:window|set_size')
  })

  test('light_logos', async ({ page }) => {
    await open(page, 'widget', false, { theme: 'light' })
    const filters = () => page.locator('img:not(.theme img, .bar img)').evaluateAll(all => all.map(img => getComputedStyle(img).filter))
    const bar = () => page.locator('.card[data-tool=codex] i').first().evaluate(node => getComputedStyle(node).backgroundImage)
    expect(await filters()).toEqual(['invert(1)', 'none', 'none'])
    expect(await bar()).toContain('rgb(28, 28, 30) 34%')
    await page.evaluate(() => window.emit('open-settings'))
    await expect(page.locator('.tool')).toHaveCount(3)
    expect(await filters()).toEqual(['none', 'none', 'invert(1)', 'invert(1)', 'invert(1)'])
    await page.keyboard.press('Escape')
    await page.evaluate(() => window.emit('theme-changed', 'dark'))
    expect(await filters()).toEqual(['none', 'none', 'none'])
    expect(await bar()).toContain('rgb(255, 255, 255) 34%')
  })

  test('themes_readable', async ({ page }) => {
    const stale = { checked_at: Math.floor(Date.now() / 1000) - 480, failed: true }
    const [codex, claude, agy] = snapshot.readings
    const far = used => limit(used, 9e8)
    await open(page, 'widget', false, { readings: [{ ...codex, ...stale, five: far(85), week: far(95) }, { ...claude, ...stale, five: null }, agy] })
    // Every visible text against the nearest painted background, faded parts included.
    const poor = () => page.evaluate(() => {
      const numbers = color => color.match(/[\d.]+/g).map(Number)
      const light = color => color.map(c => c / 255).map(c => c <= .04045 ? c / 12.92 : ((c + .055) / 1.055) ** 2.4)
        .reduce((sum, c, i) => sum + c * [.2126, .7152, .0722][i], 0)
      const words = document.createTreeWalker(document.querySelector('main'), NodeFilter.SHOW_TEXT)
      const found = []
      while (words.nextNode()) {
        const node = words.currentNode.parentElement
        if (node.closest('.grip, button:disabled')) continue
        let [opacity, back] = [1, null]
        for (let up = node; up; up = up.parentElement) {
          const style = getComputedStyle(up)
          const [r, g, b, a = 1] = numbers(style.backgroundColor)
          if (!back && a) back = [r, g, b]
          if (!back || up === node) opacity *= style.opacity
        }
        const text = numbers(getComputedStyle(node).color).slice(0, 3).map((c, i) => c * opacity + back[i] * (1 - opacity))
        const [low, high] = [light(text), light(back)].sort((a, b) => a - b)
        const ratio = (high + .05) / (low + .05)
        if (ratio < (node.closest('.off') ? 3 : 4.5)) found.push(`${words.currentNode.data} ${ratio.toFixed(2)}`)
      }
      return found
    })
    for (const name of ['dark', 'light']) {
      await page.evaluate(name => window.emit('theme-changed', name), name)
      expect(await theme(page)).toBe(name)
      expect(await poor(), name + ' summary').toEqual([])
      await page.getByRole('button', { name: 'Codex 상세 보기' }).click()
      await expect(page.locator('.days li')).toHaveCount(7)
      expect(await poor(), name + ' details').toEqual([])
      await page.evaluate(() => window.emit('open-settings'))
      await expect(page.locator('.tool')).toHaveCount(3)
      expect(await poor(), name + ' settings').toEqual([])
      await page.keyboard.press('Escape')
    }
  })

  const fast = page => page.getByRole('switch', { name: '빠른 조회' })
  const switched = page => page.evaluate(() => window.calls.filter(([cmd]) => cmd === 'set_fast').map(([, args]) => args.enabled))

  test('fast_switch', async ({ page }) => {
    await open(page, 'widget', false, { fast: true })
    await page.evaluate(() => window.emit('open-settings'))
    await expect(fast(page)).toBeChecked()
    await expect(fast(page)).toHaveAccessibleDescription('응답 직후 사용률을 반영합니다. Claude는 상태줄 설정이 변경됩니다.')
    await page.locator('.tool[data-tool=agy]').press('ArrowUp')
    await page.getByRole('checkbox', { name: 'Codex' }).check()
    await fast(page).click()
    await expect(fast(page)).toBeDisabled()
    await fast(page).click({ force: true })
    expect(await switched(page)).toEqual([false])
    await page.evaluate(() => window.answer())
    await expect(fast(page)).toBeEnabled()
    await expect(fast(page)).not.toBeChecked()
    expect(await order(page)).toEqual(['agy', 'claude', 'codex'])
    await expect(page.getByRole('checkbox', { name: 'Codex' })).toBeChecked()
    expect(await chosen(page)).toEqual([])
  })

  test('fast_switch_reverts', async ({ page }) => {
    await open(page, 'widget')
    await page.evaluate(() => window.emit('open-settings'))
    await expect(fast(page)).not.toBeChecked()
    await fast(page).click()
    expect(await switched(page)).toEqual([true])
    await page.evaluate(() => window.refuse('failed'))
    await expect(fast(page)).toBeEnabled()
    await expect(fast(page)).not.toBeChecked()
  })

  // Linking Claude writes the limits file, which would make an unfinished first run look finished.
  test('fast_waits_for_first_run', async ({ page }) => {
    await open(page, 'widget', true)
    await expect(fast(page)).toBeDisabled()
  })

  const autostart = page => page.getByRole('switch', { name: 'Windows 시작 시 실행' })
  const registered = page => page.evaluate(() => window.calls.filter(([cmd]) => cmd === 'set_autostart').map(([, args]) => args.enabled))

  test('autostart_switch', async ({ page }) => {
    await open(page, 'widget', false, { autostart: true })
    await page.evaluate(() => window.emit('open-settings'))
    await expect(autostart(page)).toBeChecked()
    await expect(fast(page)).not.toBeChecked()
    await expect(autostart(page)).toHaveAccessibleDescription('로그인하면 위젯이 자동으로 켜집니다.')
    await page.locator('.tool[data-tool=agy]').press('ArrowUp')
    await autostart(page).click()
    await expect(autostart(page)).toBeDisabled()
    await autostart(page).click({ force: true })
    expect(await registered(page)).toEqual([false])
    await page.evaluate(() => window.answer(false))
    await expect(autostart(page)).toBeEnabled()
    await expect(autostart(page)).not.toBeChecked()
    expect(await order(page)).toEqual(['agy', 'claude', 'codex'])
    expect(await switched(page)).toEqual([])
  })

  // Windows may refuse, for example on a managed PC.
  test('autostart_shows_real_state', async ({ page }) => {
    await open(page, 'widget')
    await page.evaluate(() => window.emit('open-settings'))
    for (const settle of [() => window.answer(false), () => window.refuse('failed')]) {
      await autostart(page).click()
      await expect(autostart(page)).toBeDisabled()
      await page.evaluate(settle)
      await expect(autostart(page)).toBeEnabled()
      await expect(autostart(page)).not.toBeChecked()
    }
    expect(await registered(page)).toEqual([true, true])
    await autostart(page).click()
    await page.evaluate(() => window.answer(true))
    await expect(autostart(page)).toBeChecked()
  })

  test('autostart_works_on_first_run', async ({ page }) => {
    await open(page, 'widget', true)
    await expect(autostart(page)).toBeEnabled()
  })

  test('hidden_popup_skips_first_run', async ({ page }) => {
    await open(page, 'popup', true)
    await expect(page.locator('.tool')).toHaveCount(0)
  })

  test('drag_reorders_not_window', async ({ page }) => {
    await open(page, 'widget', true)
    const [x, y] = await press(page, 'codex')
    await page.mouse.move(x, y - 120, { steps: 12 })
    await page.mouse.up()
    expect(await order(page)).toEqual(['codex', 'claude', 'agy'])
    expect(await calls(page)).not.toContain('plugin:window|start_dragging')
    const title = await page.getByRole('heading', { name: '사용할 도구' }).boundingBox()
    await page.mouse.move(title.x + 5, title.y + 5)
    await page.mouse.down()
    await page.mouse.move(title.x + 40, title.y + 5)
    expect(await calls(page)).toContain('plugin:window|start_dragging')
  })

  test('drag_ends_outside', async ({ page }) => {
    await open(page, 'widget', true)
    const [, y] = await press(page, 'agy')
    await page.mouse.move(-60, y - 60, { steps: 8 })
    await expect(page.locator('.tool.drag')).toHaveCount(1)
    await page.mouse.up()
    await expect(page.locator('.tool.drag')).toHaveCount(0)
    expect(await page.locator('.tool').evaluateAll(rows => rows.map(row => row.style.transform))).toEqual(['', '', ''])
    expect(await order(page)).toEqual(['agy', 'claude', 'codex'])
  })

  test('arrow_keys_reorder', async ({ page }) => {
    await open(page, 'widget', true)
    const agy = page.locator('.tool[data-tool=agy]')
    await agy.press('ArrowUp')
    expect(await order(page)).toEqual(['agy', 'claude', 'codex'])
    await expect(agy).toBeFocused()
    await agy.press('ArrowUp')
    await agy.press('ArrowDown')
    expect(await order(page)).toEqual(['claude', 'agy', 'codex'])
  })

  test('needs_one_tool', async ({ page }) => {
    await open(page, 'widget', true)
    await expect(page.locator('.tag')).toHaveText(['작업표시줄 1', '작업표시줄 2'])
    await page.getByRole('checkbox', { name: 'Codex' }).check()
    await expect(page.locator('.tag')).toHaveCount(2)
    for (const name of ['Claude', 'Antigravity', 'Codex']) await page.getByRole('checkbox', { name }).uncheck()
    await expect(page.locator('.tag')).toHaveCount(0)
    await expect(page.getByRole('button', { name: '완료' })).toBeDisabled()
  })

  test('settings_open_in_one_window', async ({ page }) => {
    await open(page, 'widget')
    await page.evaluate(() => window.emit('open-settings', null, 'popup'))
    await page.waitForTimeout(200)
    await expect(page.locator('.tool')).toHaveCount(0)
  })

  // The desktop widget can be off, still asking, while the popup is used to choose.
  test('chosen_elsewhere_closes_settings', async ({ page }) => {
    await open(page, 'widget', true)
    await page.evaluate(() => window.emit('tools-chosen'))
    await expect(page.locator('.card')).toHaveCount(3)
    await expect(page.locator('.tool')).toHaveCount(0)
  })

  test('settings_survive_updates', async ({ page }) => {
    await open(page, 'widget')
    await page.getByRole('button', { name: 'Codex 상세 보기' }).click()
    await page.evaluate(() => window.emit('open-settings'))
    await expect(page.locator('.tool')).toHaveCount(3)
    await page.locator('.tool[data-tool=agy]').press('ArrowUp')
    await page.evaluate(snapshot => window.emit('usage-changed', { ...snapshot, revision: 2 }), snapshot)
    await page.evaluate(() => window.emit('open-settings'))
    expect(await order(page)).toEqual(['agy', 'claude', 'codex'])
    await page.keyboard.press('Escape')
    await expect(page.locator('.card')).toHaveCount(3)
    expect(await chosen(page)).toEqual([])
  })

  test('popup_escape', async ({ page }) => {
    await open(page, 'popup')
    await page.getByRole('button', { name: 'Codex 상세 보기' }).click()
    await page.keyboard.press('Escape')
    await expect(page.locator('.card')).toHaveCount(3)
    expect(await calls(page)).not.toContain('close_popup')
    await page.keyboard.press('Escape')
    expect(await calls(page)).toContain('close_popup')
  })

  const bar = (page, name) => page.locator('.bar').getByRole('button', { name })
  const picks = page => page.evaluate(() => window.calls.filter(([cmd]) => cmd === 'menu').map(([, args]) => args.id))

  for (const label of ['widget', 'popup']) {
    test('bar_replaces_menu_in_' + label, async ({ page }) => {
      await open(page, label)
      // The popup is always on top, so only the desktop widget has a pin.
      const pin = label === 'widget'
      const names = ['바탕화면 위젯', '작업표시줄 위젯', '새로고침', ...pin ? ['항상 위'] : [], '설정', '종료']
      expect(await page.locator('.bar button').evaluateAll(all => all.map(button => button.title))).toEqual(names)
      for (const name of names) await bar(page, name).click()
      expect(await picks(page)).toEqual(['desktop', 'taskbar', ...pin ? ['pinned'] : [], 'settings', 'quit'])
      expect(await calls(page)).toContain('refresh')
      await expect(page.locator('.card')).toHaveCount(3)
      const before = (await calls(page)).length
      await page.locator('.card').first().click({ button: 'right' })
      expect(await calls(page)).toHaveLength(before)
      await page.locator('.card').first().click()
      await expect(page.locator('.bar')).toHaveCount(0)
    })
  }

  test('bar_shows_widgets', async ({ page }) => {
    await open(page, 'widget')
    const pressed = async () => [await bar(page, '바탕화면 위젯').getAttribute('aria-pressed'), await bar(page, '작업표시줄 위젯').getAttribute('aria-pressed')]
    expect(await pressed()).toEqual(['true', 'true'])
    await page.evaluate(() => window.emit('widgets-changed', { desktop: true, taskbar: false, pinned: false }))
    expect(await pressed()).toEqual(['true', 'false'])
    // The last one on screen cannot be turned off.
    await expect(bar(page, '바탕화면 위젯')).toBeDisabled()
    await expect(bar(page, '작업표시줄 위젯')).toBeEnabled()
    await expect(bar(page, '항상 위')).toHaveAttribute('aria-pressed', 'false')
    await page.evaluate(() => window.emit('widgets-changed', { desktop: true, taskbar: false, pinned: true }))
    await expect(bar(page, '항상 위')).toHaveAttribute('aria-pressed', 'true')
    await expect(bar(page, '항상 위')).toBeEnabled()
    await expect(bar(page, '바탕화면 위젯')).toBeDisabled()
    await page.evaluate(() => window.emit('usage-changed', { revision: 9, readings: [] }))
    await expect(page.locator('.bar')).toHaveCount(0)
  })

  const refreshes = async page => (await calls(page)).filter(cmd => cmd === 'refresh').length
  const spin = button => button.locator('img').evaluate(img => {
    const { animationName, opacity } = getComputedStyle(img)
    return [animationName, opacity]
  })

  test('refresh_button', async ({ page }) => {
    await open(page, 'widget')
    const idle = bar(page, /^새로고침$/)
    const busy = bar(page, '새로고침 중')
    expect((await spin(idle))[0]).toBe('none')
    await idle.press('Enter')
    await expect(busy).toHaveAttribute('title', '새로고침 중')
    expect((await spin(busy))[0]).toBe('spin')
    await busy.press('Enter')
    expect(await refreshes(page)).toBe(1)
    await page.waitForTimeout(300)
    // The quickest tool redraws everything while the others are still being asked.
    await page.evaluate(snapshot => window.emit('usage-changed', { ...snapshot, revision: 2 }), snapshot)
    await expect(busy).toBeFocused()
    expect((await spin(busy))[0]).toBe('spin')
    // It goes on where it was, instead of starting over.
    expect(await busy.locator('img').evaluate(img => parseFloat(getComputedStyle(img).animationDelay))).toBeLessThan(-0.29)
    await page.locator('.card').first().click()
    await page.keyboard.press('Escape')
    await expect(busy).toBeVisible()
    await page.evaluate(() => window.answer(null))
    await expect(idle).toBeVisible()
    await idle.click()
    await expect(busy).toBeVisible()
    expect(await refreshes(page)).toBe(2)
  })

  test('refresh_recovers', async ({ page }) => {
    await open(page, 'popup')
    await bar(page, '새로고침').click()
    await expect(bar(page, '새로고침 중')).toBeVisible()
    await page.evaluate(() => window.refuse('no'))
    await expect(bar(page, /^새로고침$/)).toBeVisible()
  })

  test('refresh_reduced_motion', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' })
    await open(page, 'widget')
    await bar(page, '새로고침').click()
    const busy = bar(page, '새로고침 중')
    await busy.hover()
    expect(await spin(busy)).toEqual(['none', '0.3'])
    await page.mouse.move(0, 400)
    expect(await spin(busy)).toEqual(['none', '0.3'])
  })

  test('bar_icons_line_up', async ({ page }) => {
    await open(page, 'widget')
    const middles = await page.locator('.bar img').evaluateAll(all => all.map(img => { const { top, height } = img.getBoundingClientRect(); return top + height / 2 }))
    expect(new Set(middles).size).toBe(1)
    const edges = await page.evaluate(() => {
      const box = part => document.querySelector(part).getBoundingClientRect()
      return [box('.bar button:first-child img').left - box('.card > img').left, box('.card aside').right - box('.bar button:last-child img').right]
    })
    expect(edges.map(edge => Math.abs(Math.trunc(edge)))).toEqual([0, 0])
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
