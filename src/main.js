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
let shown = {}
// The newer version, if any, and what puts it into the open settings.
let version = null
let showUpdate = null

// When the running refresh started. One turn of its icon takes as long as `spin` in the styles.
let busy = 0
const TURN = 800

const menu = id => id === 'refresh' ? refresh() : invoke('menu', { id }).catch(console.error)

async function refresh() {
  if (busy) return
  busy = Date.now()
  redraw()
  await invoke('refresh').catch(console.error)
  // The icon finishes its turn, so even a quick answer shows.
  await new Promise(done => setTimeout(done, TURN - (Date.now() - busy) % TURN))
  busy = 0
  redraw()
}

function select(tool) {
  selected = tool
  redraw()
}

function redraw() {
  if (!picker) {
    root.className = ''
    render(root, current, selected, Math.floor(Date.now() / 1000), select, { shown, version, busy, run: menu })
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
  showUpdate = renderSettings(root, picker, {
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
    }),
    setAutostart: enabled => invoke('set_autostart', { enabled }).catch(error => {
      console.error(error)
      return !enabled
    }),
    checkUpdate: () => invoke('check_update'),
    installUpdate: () => invoke('install_update')
  })
  redraw()
}

function closeSettings() {
  picker = null
  select(null)
}

// Cards fill the window, so a drag may start on one. A press that stays put is still a click.
function enableDrag() {
  let from = null
  document.addEventListener('pointerdown', event => {
    // Dragging a row in the settings changes the order instead.
    const moves = event.button === 0 && !event.target.closest('.tool')
    from = moves ? [event.screenX, event.screenY] : null
  })
  document.addEventListener('pointerup', () => { from = null })
  document.addEventListener('pointermove', event => {
    if (!from || Math.hypot(event.screenX - from[0], event.screenY - from[1]) < 5) return
    from = null
    getCurrentWindow().startDragging().catch(console.error)
  })
}

async function start() {
  const popup = getCurrentWindow().label === 'popup'
  if (!popup) enableDrag()
  document.addEventListener('contextmenu', event => event.preventDefault())
  document.addEventListener('keydown', event => {
    if (event.key !== 'Escape') return
    if (picker) {
      if (!picker.first) closeSettings()
    } else if (selected) select(null)
    else if (popup) invoke('close_popup').catch(console.error)
  })
  // The popup is always on top, so it has no pin.
  const showState = ({ desktop, taskbar, pinned }) => { shown = popup ? { desktop, taskbar } : { desktop, taskbar, pinned } }
  await listen('widgets-changed', event => {
    showState(event.payload)
    redraw()
  })
  await listen('update-found', event => {
    version = event.payload
    if (picker) showUpdate(version)
    redraw()
  })
  await listen('theme-changed', event => applyTheme(event.payload))
  // Nothing may be drawn before this, or a light widget would start out dark.
  const saved = await invoke('picker')
  applyTheme(saved.theme)
  showState(saved)
  version = saved.update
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
