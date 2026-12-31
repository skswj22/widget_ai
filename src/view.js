import gpt from './logos/gpt.svg'
import claude from './logos/claude.svg'
import agy from './logos/agy.svg'
import desktop from './logos/desktop.svg'
import pin from './logos/pin.svg'
import quit from './logos/quit.svg'
import refresh from './logos/refresh.svg'
import settings from './logos/settings.svg'
import taskbar from './logos/taskbar.svg'
import './widget.css'

export const tools = {
  codex: ['Codex', gpt, 'var(--text)'],
  claude: ['Claude', claude, '#d97757'],
  agy: ['Antigravity', agy, '#4896ff']
}

export function element(tag, text, className) {
  const node = document.createElement(tag)
  if (text != null) node.textContent = text
  if (className) node.className = className
  return node
}

export function formatReset(resetAt, nowSeconds) {
  if (!resetAt || resetAt <= nowSeconds) return '—'
  const minutes = Math.ceil((resetAt - nowSeconds) / 60)
  const units = [[Math.floor(minutes / 1440), '일'], [Math.floor(minutes / 60) % 24, '시간'], [minutes % 60, '분']]
  return units.filter(([value]) => value).slice(0, 2).map(([value, unit]) => value + unit).join(' ')
}

export function logo(tool) {
  const image = element('img')
  const [name, src] = tools[tool]
  image.src = src
  image.alt = name
  return image
}

function bar(limit) {
  const item = element('i')
  item.style.setProperty('--v', (limit?.used ?? 0) + '%')
  return item
}

function percentage(limit) {
  const level = limit?.used > 90 ? 'full' : limit?.used > 80 ? 'high' : null
  return element('b', limit ? Math.round(limit.used) + '%' : '—', level)
}

function ago(seconds) {
  const [size, unit] = seconds >= 86400 ? [86400, '일'] : seconds >= 3600 ? [3600, '시간'] : [60, '분']
  return Math.floor(seconds / size) + unit + ' 전'
}

/** Empty while the limits are fine. One failure usually passes, so it only counts after three minutes. */
function failure(reading, now) {
  if (!reading.failed) return ''
  if (!reading.five && !reading.week) return '조회 실패'
  const age = now - reading.checked_at
  return age > 180 ? ago(age) + ' 값' : ''
}

function checked(reading, now) {
  const failed = failure(reading, now)
  if (failed) return failed === '조회 실패' ? failed : '조회 실패 · ' + failed
  if (!reading.checked_at) return '확인 중'
  const age = now - reading.checked_at
  return age < 60 ? '방금 확인' : ago(age) + ' 확인'
}

function summary(reading, now, select) {
  const card = element('button', null, 'card')
  card.dataset.tool = reading.tool
  card.style.setProperty('--accent', tools[reading.tool][2])
  const failed = failure(reading, now)
  card.setAttribute('aria-label', tools[reading.tool][0] + ' 상세 보기' + (failed && ', ' + failed))
  card.onclick = () => select(reading.tool)
  const bars = element('aside')
  for (const [key, label] of [['five', '5H'], ['week', '1W']]) {
    const row = element('span', label)
    row.append(bar(reading[key]), percentage(reading[key]))
    bars.append(row)
  }
  const reset = element('small')
  if (failed) reset.append(element('span', failed))
  if (reading.plan) reset.append(element('strong', reading.plan))
  reset.append('↻ ' + ['five', 'week'].map(key => formatReset(reading[key]?.reset_at, now)).join(' / '))
  card.append(logo(reading.tool), bars, reset)
  return card
}

/**
 * `shown` says what is on. The last widget cannot be turned off. Without `pinned` there is no pin.
 * `busy` is when the running refresh started, or 0.
 */
function toolbar({ shown, version, busy, run }) {
  const bar = element('nav', null, 'bar')
  const items = [['desktop', '바탕화면 위젯', desktop], ['taskbar', '작업표시줄 위젯', taskbar], ['refresh', busy ? '새로고침 중' : '새로고침', refresh], ['settings', '설정', settings], ['quit', '종료', quit]]
  if ('pinned' in shown) items.splice(3, 0, ['pinned', '항상 위', pin])
  for (const [id, name, src] of items) {
    const button = element('button')
    const image = element('img')
    image.src = src
    image.alt = ''
    button.dataset.tool = id
    button.title = name
    button.setAttribute('aria-label', name)
    if (id in shown) {
      button.setAttribute('aria-pressed', shown[id])
      button.disabled = id !== 'pinned' && shown[id] && shown.desktop !== shown.taskbar
    }
    if (id === 'settings' && version) {
      button.className = 'new'
      button.setAttribute('aria-label', name + ', 새 버전 있음')
    }
    if (id === 'refresh' && busy) {
      button.className = 'busy'
      // Every redraw makes a new icon, which goes on from where the old one was.
      image.style.animationDelay = busy - Date.now() + 'ms'
    }
    button.onclick = () => run(id)
    button.append(image)
    bar.append(button)
  }
  return bar
}

const full = count => count.toLocaleString('ko-KR')
const short = new Intl.NumberFormat('ko-KR', { notation: 'compact' })

/** One column for each of the last seven days. The busiest day is 54px tall. */
function chart(tokens, now) {
  const list = element('ol', null, 'days')
  const most = Math.max(...tokens)
  tokens.forEach((count, i) => {
    const day = new Date(now * 1000)
    day.setDate(day.getDate() + i - 6)
    const column = element('li')
    column.title = full(count)
    column.append(element('span', i === 6 ? '오늘' : day.toLocaleDateString('ko-KR', { weekday: 'short' })), element('span', short.format(count)))
    if (count) {
      const bar = element('div')
      bar.style.height = Math.max(2, count / most * 54) + 'px'
      column.append(bar)
    }
    list.append(column)
  })
  return list
}

function details(root, reading, now, select) {
  const header = element('header')
  const back = element('button', '‹')
  back.setAttribute('aria-label', '뒤로')
  back.onclick = () => select(null)
  header.append(back, logo(reading.tool), element('strong', tools[reading.tool][0]))
  if (reading.plan) header.append(element('em', reading.plan))
  header.append(element('span', reading.email ?? '—'))
  const panel = element('section', null, 'panel')
  panel.style.setProperty('--accent', tools[reading.tool][2])
  for (const [key, label] of [['five', '5H'], ['week', '1W']]) {
    const limit = reading[key]
    const wrapper = element('div', null, 'limit')
    const row = element('div', null, 'row')
    row.append(element('strong', label + ' 사용률'), percentage(limit))
    const time = formatReset(limit?.reset_at, now)
    wrapper.append(row, bar(limit), element('small', time === '—' ? '↻ —' : '↻ ' + time + ' 후 초기화'))
    panel.append(wrapper)
  }
  root.append(header, panel)
  const tokens = element('section', null, 'panel tokens')
  tokens.append(element('h2', '토큰 사용량'))
  tokens.style.setProperty('--accent', tools[reading.tool][2])
  const days = reading.tokens
  for (const [label, count] of [['오늘', days?.[6]], ['주간', days?.reduce((sum, day) => sum + day)]]) {
    const row = element('div', null, 'row')
    row.append(element('span', label), element('b', count == null ? '—' : full(count)))
    tokens.append(row)
  }
  if (days) tokens.append(chart(days, now))
  root.append(tokens, element('p', checked(reading, now), 'checked'))
}

export function render(root, snapshot, selectedTool, nowSeconds, select, menu) {
  const previous = root.querySelector('header img')?.alt
  const focused = root.querySelector(':focus')?.dataset.tool
  root.replaceChildren()
  const reading = snapshot.readings.find(item => item.tool === selectedTool)
  if (reading) {
    details(root, reading, nowSeconds, select)
    root.onkeydown = event => {
      if (event.key !== 'Escape') return
      event.stopPropagation()
      select(null)
    }
    root.querySelector('header button').focus({ preventScroll: true })
  } else {
    root.onkeydown = null
    if (menu && snapshot.readings.length) root.append(toolbar(menu))
    for (const item of snapshot.readings) root.append(summary(item, nowSeconds, select))
    const target = Array.from(root.querySelectorAll('button')).find(card => card.dataset.tool === focused || card.querySelector('img').alt === previous)
    target?.focus({ preventScroll: true })
  }
}
