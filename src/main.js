import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow, LogicalSize } from '@tauri-apps/api/window'
import { applyTheme, renderSettings } from './settings.js'
import { render } from './view.js'

const root = document.querySelector('#widget')
let selected = null
let current = { revision: -1, readings: [] }
// Set while the settings are open. Updates must not redraw them, or the unsaved order is lost.
let picker = null

function select(tool) {
  selected = tool
  redraw()
}

function redraw() {
  if (!picker) {
    root.className = ''
    render(root, current, selected, Math.floor(Date.now() / 1000), select)
  }
  const height = Math.ceil(root.getBoundingClientRect().height)
  // An empty window is not drawn and has no height.
  if (height && height !== window.innerHeight) {
    getCurrentWindow().setSize(new LogicalSize(454, height)).catch(console.error)
  }
}

function update(value) {
  if (value.revision <= current.revision) return
  current = value
  redraw()
}

function openSettings(value) {
  if (picker) return
  picker = value
  selected = null
  renderSettings(root, picker, {
    async done(tools) {
      await invoke('choose_tools', { tools })
      const latest = await invoke('snapshot')
      closeSettings()
      update(latest)
    },
    openRepo: () => invoke('open_repo').catch(console.error),
    setTheme: theme => invoke('set_theme', { theme }).catch(console.error),
    setFast: enabled => invoke('set_fast', { enabled }).then(() => enabled, error => {
      console.error(error)
      return !enabled
    })
  })
  redraw()
}

function closeSettings() {
  picker = null
  select(null)
}

const showMenu = () => invoke('show_menu').catch(console.error)

// Cards fill the window, so one press can be a click, a drag of the window, or a long press for the menu.
function enablePress(popup) {
  let press = null
  let held = false
  document.addEventListener('pointerdown', event => {
    held = false
    // Dragging a row in the settings changes the order instead.
    const own = event.button === 0 && !event.target.closest('.tool')
    press = own ? { x: event.screenX, y: event.screenY, at: event.timeStamp } : null
  })
  document.addEventListener('pointermove', event => {
    if (!press || Math.hypot(event.screenX - press.x, event.screenY - press.y) < 5) return
    press = null
    if (!popup) getCurrentWindow().startDragging().catch(console.error)
  })
  // An open menu would take the release as a choice, so it waits for that.
  document.addEventListener('pointerup', event => {
    held = !!press && !picker && event.timeStamp - press.at >= 600
    press = null
    if (held) showMenu()
  })
  document.addEventListener('click', event => {
    if (held) event.stopPropagation()
    held = false
  }, true)
  // Besides the right button and the keyboard, some touch screens send this for a long press too.
  document.addEventListener('contextmenu', event => {
    event.preventDefault()
    press = null
    if (!held) showMenu()
  })
}

async function start() {
  const popup = getCurrentWindow().label === 'popup'
  enablePress(popup)
  document.addEventListener('keydown', event => {
    if (event.key !== 'Escape') return
    if (picker) {
      if (!picker.first) closeSettings()
    } else if (selected) select(null)
    else if (popup) invoke('close_popup').catch(console.error)
  })
  await listen('theme-changed', event => applyTheme(event.payload))
  // Nothing may be drawn before this, or a light widget would start out dark.
  const saved = await invoke('picker')
  applyTheme(saved.theme)
  await listen('popup-closed', () => { if (popup) closeSettings() })
  await listen('tools-chosen', () => { if (picker) closeSettings() })
  // The plain `listen` would also hear requests meant for the other window.
  await getCurrentWindow().listen('open-settings', async () => openSettings(await invoke('picker')))
  await listen('usage-changed', event => update(event.payload))
  update(await invoke('snapshot'))
  // Only the desktop widget asks on the first run. A hidden popup would stay on the settings.
  if (!popup && saved.first) openSettings(saved)
  setInterval(redraw, 60000)
}

if (window.__TAURI_INTERNALS__) start().catch(console.error)
