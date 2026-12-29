import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow, LogicalSize } from '@tauri-apps/api/window'
import { render } from './view.js'

const root = document.querySelector('#widget')
let selected = null
let current = { revision: -1, readings: [] }

function select(tool) {
  selected = tool
  redraw()
}

function redraw() {
  render(root, current, selected, Math.floor(Date.now() / 1000), select)
  const height = Math.ceil(root.getBoundingClientRect().height)
  if (height !== window.innerHeight) {
    getCurrentWindow().setSize(new LogicalSize(454, height)).catch(console.error)
  }
}

function update(value) {
  if (value.revision <= current.revision) return
  current = value
  redraw()
}

// Cards fill the window, so a drag may start on one. A press that stays put is still a click.
function enableDrag() {
  let from = null
  document.addEventListener('pointerdown', event => {
    from = event.button === 0 ? [event.screenX, event.screenY] : null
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
  document.addEventListener('contextmenu', event => {
    event.preventDefault()
    invoke('show_menu').catch(console.error)
  })
  document.addEventListener('keydown', event => {
    if (event.key !== 'Escape') return
    if (selected) select(null)
    else if (popup) invoke('close_popup').catch(console.error)
  })
  await listen('popup-closed', () => { if (popup) select(null) })
  await listen('usage-changed', event => update(event.payload))
  update(await invoke('snapshot'))
  setInterval(redraw, 60000)
}

if (window.__TAURI_INTERNALS__) start().catch(console.error)
