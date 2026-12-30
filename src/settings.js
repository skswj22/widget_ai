import { version } from '../package.json'
import github from './logos/github.svg'
import moon from './logos/moon.svg'
import refreshIcon from './logos/refresh.svg'
import sun from './logos/sun.svg'
import { element, logo, tools } from './view.js'

export function applyTheme(theme) {
  document.documentElement.dataset.theme = theme
  for (const button of document.querySelectorAll('.theme button')) button.setAttribute('aria-pressed', button.value === theme)
}

function icon(src) {
  const image = element('img')
  image.src = src
  image.alt = ''
  return image
}

/** Lets the user pick tools and put them in order. `done` gets the picked ones from top to bottom. Returns what shows a newer version. */
export function renderSettings(root, picker, { done, openRepo, setTheme, setFast, setAutostart, checkUpdate, installUpdate }) {
  root.replaceChildren()
  root.className = 'settings'
  root.onkeydown = null
  const hint = element('p', '표시할 도구를 선택하고 드래그하여 순서를 지정하십시오.')
  hint.append(element('br'), '상위 2개 항목이 작업표시줄에 표시됩니다.')
  const list = element('ul')
  const finish = element('button', '완료', 'done')
  const picked = () => [...list.children].filter(row => row.querySelector('input').checked)

  function refresh() {
    const rows = picked()
    for (const row of list.children) {
      const place = rows.indexOf(row)
      row.classList.toggle('off', place < 0)
      row.querySelector('.tag')?.remove()
      if (place === 0 || place === 1) row.append(element('span', `작업표시줄 ${place + 1}`, 'tag'))
    }
    finish.disabled = !rows.length
  }

  // Moves the neighbour, not the row itself: a row taken out of the page loses the pointer and focus.
  function move(row, step) {
    const other = step < 0 ? row.previousElementSibling : row.nextElementSibling
    if (!other) return false
    if (step < 0) row.after(other)
    else row.before(other)
    refresh()
    return true
  }

  function drag(row, event) {
    if (event.button !== 0 || event.target.matches('input')) return
    let from = event.clientY
    row.setPointerCapture(event.pointerId)
    row.classList.add('drag')
    row.onpointermove = ({ clientY }) => {
      const step = Math.sign(clientY - from)
      const height = row.offsetHeight + parseFloat(getComputedStyle(list).rowGap)
      while (Math.abs(clientY - from) > height / 2 && Math.sign(clientY - from) === step && move(row, step)) from += step * height
      row.style.transform = `translateY(${clientY - from}px)`
    }
    row.onlostpointercapture = () => {
      row.onpointermove = null
      row.style.transform = ''
      row.classList.remove('drag')
    }
  }

  // Applied at once, unlike the tools, which wait for `done`. `set` answers with the state it ended in.
  function toggle(id, name, text, set) {
    const card = element('label', null, 'link')
    const about = element('div')
    const detail = element('small', text)
    detail.id = id + '-detail'
    const input = element('input')
    input.type = 'checkbox'
    input.setAttribute('role', 'switch')
    input.setAttribute('aria-label', name)
    input.setAttribute('aria-describedby', detail.id)
    input.checked = picker[id]
    input.onchange = async () => {
      input.disabled = true
      input.checked = await set(input.checked)
      input.disabled = false
    }
    about.append(element('span', name, 'name'), detail)
    card.append(about, input)
    return card
  }

  for (const { tool, selected, installed } of picker.tools) {
    const row = element('li', null, 'tool')
    const [name] = tools[tool]
    const check = element('input')
    check.type = 'checkbox'
    check.checked = selected
    check.setAttribute('aria-label', name)
    check.onchange = refresh
    const label = element('span', name, 'name')
    if (!installed) label.append(element('small', '설치되지 않음'))
    row.dataset.tool = tool
    row.tabIndex = 0
    row.setAttribute('aria-label', name + ', 위아래 방향키로 순서 바꾸기')
    row.onpointerdown = event => drag(row, event)
    row.onkeydown = event => {
      const step = { ArrowUp: -1, ArrowDown: 1 }[event.key]
      if (!step) return
      event.preventDefault()
      move(row, step)
    }
    row.append(element('span', '≡', 'grip'), check, logo(tool), label)
    list.append(row)
  }
  finish.onclick = () => done(picked().map(row => row.dataset.tool))
  const fast = toggle('fast', '빠른 조회', '응답 직후 사용률을 반영합니다. Claude는 상태줄 설정이 변경됩니다.', setFast)
  fast.querySelector('input').disabled = picker.first
  const autostart = toggle('autostart', 'Windows 시작 시 실행', '로그인하면 위젯이 자동으로 켜집니다.', setAutostart)
  const footer = element('footer')
  const repo = element('button', null, 'repo')
  repo.append(icon(github), element('span', 'v' + version))
  repo.setAttribute('aria-label', 'GitHub 저장소 열기, v' + version)
  repo.onclick = openRepo
  const check = element('button', null, 'check')
  const answer = element('span')
  answer.setAttribute('role', 'status')
  check.title = '업데이트 확인'
  check.setAttribute('aria-label', check.title)
  check.append(icon(refreshIcon), answer)
  check.onclick = async () => {
    check.disabled = true
    answer.textContent = '확인 중'
    answer.textContent = await checkUpdate().then(version => version ? '' : '최신 버전', () => '확인 실패')
    check.disabled = false
  }
  const versions = element('div', null, 'versions')
  versions.append(repo, check)
  const themes = element('div', null, 'theme')
  for (const [value, name, src] of [['light', '라이트 모드', sun], ['dark', '다크 모드', moon]]) {
    const button = element('button')
    button.value = value
    button.setAttribute('aria-label', name)
    button.onclick = () => setTheme(value)
    button.append(icon(src))
    themes.append(button)
  }
  footer.append(versions, themes, finish)
  root.append(element('h1', '사용할 도구'), hint, list, fast, autostart, footer)
  applyTheme(document.documentElement.dataset.theme)
  refresh()

  const card = element('div', null, 'link new')
  const title = element('span', null, 'name')
  const note = element('small')
  const install = element('button', '설치', 'install')
  const text = element('div')
  text.append(title, note)
  card.append(text, install)
  function showUpdate(version) {
    if (install.disabled) return
    check.hidden = !!version
    card.remove()
    if (!version) return
    title.textContent = `새 버전 ${version}`
    note.textContent = '설치하는 동안 위젯이 잠시 꺼집니다.'
    install.onclick = async () => {
      install.disabled = true
      title.textContent = `${version} 설치 중`
      note.textContent = '설치가 끝나면 위젯이 다시 켜집니다.'
      try {
        await installUpdate()
      } catch (error) {
        console.error(error)
        install.disabled = false
        title.textContent = `${version} 설치 실패`
        note.textContent = '기존 버전이 그대로 유지됩니다.'
      }
    }
    root.prepend(card)
  }
  showUpdate(picker.update)
  return showUpdate
}
