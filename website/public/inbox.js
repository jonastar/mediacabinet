// Everything shown here was written by strangers, so it only ever goes in as
// text, never as HTML.
const $ = (id) => document.getElementById(id)
const KINDS = { bug: 'Bug', idea: 'Idea', other: 'Something else' }
const DONE = { bug: 'Fixed', idea: 'Implemented', other: 'Done' }
const STATES = { open: 'Open', planned: 'Planned', in_progress: 'In progress', closed: 'Closed' }
const REFRESH_EVERY = 60_000

let show = 'open'
let threads = []
/** The thread that's open, as it was last read. */
let current = null

class Failure extends Error {
  constructor(status, message) {
    super(message)
    this.status = status
  }
}

async function call(method, path, body) {
  let response
  try {
    response = await fetch(`api/inbox${path}`, {
      method,
      headers: body && { 'Content-Type': 'application/json' },
      body: body && JSON.stringify(body),
    })
  } catch {
    throw new Failure(0, "Couldn't reach the server. Try again.")
  }
  if (!response.ok) {
    const answer = await response.json().catch(() => ({}))
    throw new Failure(response.status, answer.error ?? `The server answered ${response.status}.`)
  }
  return response.status === 204 ? null : response.json()
}

function element(name, className, text) {
  const made = document.createElement(name)
  made.className = className
  made.textContent = text
  return made
}

function view(name) {
  for (const section of ['login', 'list', 'thread']) {
    $(section).hidden = section !== name
  }
  $('sign-out').hidden = name === 'login'
}

function problem(text) {
  $('problem').textContent = text ?? ''
  $('problem').hidden = !text
}

function failed(error) {
  if (error.status === 401 && $('login').hidden) {
    // What was being written stays, for after signing in again.
    view('login')
    $('user').focus()
    problem(null)
    return
  }
  problem(error.message)
  $('problem').scrollIntoView({ block: 'nearest' })
}

const date = (seconds) =>
  new Date(seconds * 1000).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' })

function stateLabel(kind, state, version) {
  if (state !== 'done') {
    return STATES[state] ?? state
  }
  return version ? `${DONE[kind]} in ${version}` : DONE[kind]
}

function showList() {
  const finished = (thread) => ['done', 'closed'].includes(thread.state)
  const shown = threads.filter((thread) => finished(thread) === (show === 'finished'))
  for (const button of document.querySelectorAll('[data-show]')) {
    button.setAttribute('aria-pressed', String(button.dataset.show === show))
  }
  $('threads').replaceChildren(
    ...shown.map((thread) => {
      const item = document.createElement('li')
      const link = document.createElement('a')
      link.href = `#${thread.id}`
      const text = document.createElement('span')
      text.append(
        element('strong', '', thread.title),
        element('span', 'note', `${KINDS[thread.kind]} · ${date(thread.updated_at)}`),
      )
      link.append(text)
      if (thread.waiting) {
        link.append(element('span', 'badge waiting', 'Needs a look'))
      } else if (thread.state !== 'open') {
        link.append(
          element('span', 'badge', stateLabel(thread.kind, thread.state, thread.version)),
        )
      }
      item.append(link)
      return item
    }),
  )
  $('empty').hidden = shown.length > 0
  $('empty').textContent = show === 'open' ? 'Nothing open.' : 'Nothing finished yet.'
}

function showMessage(message) {
  if (message.author === 'status') {
    const label = stateLabel(current.kind, message.state, message.version)
    return element('li', 'status note', `${label} · ${date(message.created_at)}`)
  }
  const item = element('li', message.author, '')
  const who = message.author === 'user' ? 'User' : 'You'
  item.append(
    element('span', 'note', `${who} · ${date(message.created_at)}`),
    element('p', '', message.text),
  )
  return item
}

function showThread() {
  $('title').textContent = current.title
  $('about').textContent = `${KINDS[current.kind]} · ${date(current.created_at)}`
  $('messages').replaceChildren(...current.messages.map(showMessage))
  const details = Object.entries(current.details ?? {})
  $('technical').hidden = details.length === 0
  $('details').replaceChildren(
    ...details.flatMap(([name, value]) => [
      element('dt', '', name.replaceAll('_', ' ')),
      element('dd', '', value),
    ]),
  )
  $('reply-field').hidden = !current.can_reply
  $('no-reply').hidden = current.can_reply
  if (!current.can_reply) {
    showEmail()
  }
  $('state').querySelector('[value=done]').textContent = DONE[current.kind]
}

/** From the website's form: they can only be answered by email. */
function showEmail() {
  if (!current.email) {
    $('no-reply').textContent = "Sent from the website without an email address, so you can't reply."
    return
  }
  const link = element('a', '', current.email)
  link.href = `mailto:${encodeURIComponent(current.email)}?subject=${encodeURIComponent(`Re: ${current.title}`)}`
  $('no-reply').replaceChildren('Sent from the website. Reply by email: ', link)
}

/** Puts the thread's status in the form, and empties the reply. */
function resetForm() {
  $('reply').value = ''
  $('state').value = current.state
  $('version').value = current.version ?? ''
  showVersion()
}

function showVersion() {
  $('version-field').hidden = $('state').value !== 'done'
}

async function open() {
  const id = Number(location.hash.slice(1))
  problem(null)
  try {
    if (id) {
      const thread = await call('GET', `/${id}`)
      if (Number(location.hash.slice(1)) !== id) {
        return
      }
      const same = current?.id === id
      current = thread
      showThread()
      if (!same) {
        resetForm()
      }
      view('thread')
      if (!same) {
        $('title').focus()
      }
      return
    }
    await loadList()
    current = null
    view('list')
  } catch (error) {
    if (error.status === 404) {
      await loadList().catch(() => {})
      view('list')
    }
    failed(error)
  }
}

async function loadList() {
  threads = await call('GET', '')
  const waiting = threads.filter((thread) => thread.waiting).length
  document.title = `${waiting ? `(${waiting}) ` : ''}Inbox · Media Cabinet`
  showList()
}

/** Runs what a button does, which can't be pressed again meanwhile. */
async function busy(button, action) {
  button.disabled = true
  problem(null)
  try {
    await action()
  } catch (error) {
    failed(error)
  } finally {
    button.disabled = false
  }
}

$('login-form').addEventListener('submit', (event) => {
  event.preventDefault()
  void busy(event.submitter ?? event.target.querySelector('button'), async () => {
    await call('POST', '/session', { user: $('user').value, password: $('password').value })
    $('password').value = ''
    await open()
  })
})

$('sign-out').addEventListener('click', () => {
  void busy($('sign-out'), async () => {
    await call('DELETE', '/session')
    // Leaves nothing of what was read in the page.
    location.replace(location.pathname)
  })
})

$('update').addEventListener('submit', (event) => {
  event.preventDefault()
  const id = current.id
  void busy(event.target.querySelector('[type=submit]'), async () => {
    try {
      await call('POST', `/${id}`, {
        reply: current.can_reply ? $('reply').value : '',
        state: $('state').value,
        version: $('version').value,
        seen: Math.max(...current.messages.map((message) => message.revision)),
      })
    } catch (error) {
      if (error.status === 409) {
        // Shows what's new, and keeps what was written.
        await open()
      }
      throw error
    }
    current = await call('GET', `/${id}`)
    showThread()
    resetForm()
    await loadList()
  })
})

$('delete').addEventListener('click', () => {
  if (!confirm("Delete this feedback for good? The user's own server keeps its copy.")) {
    return
  }
  void busy($('delete'), async () => {
    await call('DELETE', `/${current.id}`)
    location.hash = ''
  })
})

$('state').addEventListener('change', showVersion)
for (const button of document.querySelectorAll('[data-show]')) {
  button.addEventListener('click', () => {
    show = button.dataset.show
    showList()
  })
}
window.addEventListener('hashchange', () => void open())
setInterval(() => {
  if (!$('login').hidden || document.hidden) {
    return
  }
  // Also keeps the count in the tab's title right.
  loadList().catch(() => {})
}, REFRESH_EVERY)
void open()
