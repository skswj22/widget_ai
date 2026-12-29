import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow, LogicalSize } from '@tauri-apps/api/window'
import { render } from './view.js'

const root = document.querySelector('#widget')
let selected = null
let current = { revision: -1, readings: [] }

function redraw() {
  render(root, current, selected, Math.floor(Date.now() / 1000), tool => {
    selected = tool
    redraw()
  })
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

async function start() {
  await listen('usage-changed', event => update(event.payload))
  update(await invoke('snapshot'))
  setInterval(redraw, 60000)
}

if (window.__TAURI_INTERNALS__) start().catch(console.error)
