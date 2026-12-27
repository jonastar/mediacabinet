// The apps link here with details after the #, such as
// /feedback#app=tizen&app_version=2026.1.0. That part of an address isn't sent
// to the server, so nothing leaves the page until Send.
const form = document.getElementById('form')
const include = document.getElementById('include')
const error = document.getElementById('error')
const sent = document.getElementById('sent')
const button = form.querySelector('button')

const details = {}
for (const [name, value] of [...new URLSearchParams(location.hash.slice(1))].slice(0, 30)) {
  if (name && value) {
    details[name.slice(0, 40)] = value.slice(0, 500)
  }
}
// From an app's QR code, this browser isn't the one with the problem.
if (Object.keys(details).length === 0) {
  details.browser = navigator.userAgent.slice(0, 500)
}

const list = document.getElementById('details')
for (const [name, value] of Object.entries(details)) {
  const term = document.createElement('dt')
  term.textContent = name.replaceAll('_', ' ')
  const description = document.createElement('dd')
  description.textContent = value
  list.append(term, description)
}

form.hidden = false

form.addEventListener('submit', async (event) => {
  event.preventDefault()
  const fields = new FormData(form)
  button.disabled = true
  error.hidden = true
  const problem = await send({
    kind: fields.get('kind'),
    message: fields.get('message'),
    email: fields.get('email') || undefined,
    leave_empty: fields.get('leave_empty'),
    details: include.checked ? details : {},
  })
  button.disabled = false
  if (problem) {
    error.textContent = `${problem} You can also email contact@mediacabinet.tv.`
    error.hidden = false
    return
  }
  form.hidden = true
  sent.hidden = false
  sent.focus()
})

/** Sends it, and returns what went wrong, if anything did. */
async function send(feedback) {
  try {
    const response = await fetch('api/feedback', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(feedback),
    })
    if (response.ok) {
      return null
    }
    const answer = await response.json().catch(() => ({}))
    return answer.error ?? "Your feedback couldn't be sent."
  } catch {
    return "Couldn't reach the server. Check your connection and try again."
  }
}
