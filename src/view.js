import gpt from './logos/gpt.svg'
import claude from './logos/claude.svg'
import agy from './logos/agy.svg'
import desktop from './logos/desktop.svg'
import pin from './logos/pin.svg'
import quit from './logos/quit.svg'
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
  return element('b', limit ? Math.round(limit.used) + '%' : '—')
}

function summary(reading, now, select) {
  const card = element('button', null, 'card')
  card.dataset.tool = reading.tool
  card.style.setProperty('--accent', tools[reading.tool][2])
  card.setAttribute('aria-label', tools[reading.tool][0] + ' 상세 보기')
  card.onclick = () => select(reading.tool)
  const bars = element('aside')
  for (const [key, label] of [['five', '5H'], ['week', '1W']]) {
    const row = element('span', label)
    row.append(bar(reading[key]), percentage(reading[key]))
    bars.append(row)
  }
  const reset = element('small')
  if (reading.plan) reset.append(element('strong', reading.plan))
  reset.append('↻ ' + ['five', 'week'].map(key => formatReset(reading[key]?.reset_at, now)).join(' / '))
  card.append(logo(reading.tool), bars, reset)
  return card
}

/** `shown` says what is on. The last widget cannot be turned off. Without `pinned` there is no pin. */
function toolbar({ shown, version, run }) {
  const bar = element('nav', null, 'bar')
  const items = [['desktop', '바탕화면 위젯', desktop], ['taskbar', '작업표시줄 위젯', taskbar], ['settings', '설정', settings], ['quit', '종료', quit]]
  if ('pinned' in shown) items.splice(2, 0, ['pinned', '항상 위', pin])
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
    button.onclick = () => run(id)
    button.append(image)
    bar.append(button)
  }
  return bar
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
  if (reading.tool !== 'agy') {
    const tokens = element('section', null, 'panel tokens')
    tokens.append(element('h2', '토큰 사용량'))
    for (const [key, label] of [['today', '오늘'], ['week', '주간']]) {
      const row = element('div', null, 'row')
      row.append(element('span', label), element('b', reading.tokens?.[key]?.toLocaleString('ko-KR') ?? '—'))
      tokens.append(row)
    }
    root.append(tokens)
  }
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
