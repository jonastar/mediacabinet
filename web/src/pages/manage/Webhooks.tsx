import { useState } from 'react'
import { api, type NewWebhook, type Webhook } from '../../api/client'
import type { ApiState } from '../../api/useApi'
import { Failed, Loading } from '../../components/Status'
import { ago } from '../../lib/format'
import { SecretPanel } from './Secret'
import { ActionMenu, SidePanel } from './ui'
import ui from './ui.module.css'
import styles from './Webhooks.module.css'

const EVENTS = [
  { name: 'Wanted', types: ['item.wanted', 'item.unwanted', 'acquisition.changed'] },
  {
    name: 'Files',
    types: [
      'file.added',
      'file.missing',
      'file.upgraded',
      'link.created',
      'match.needs_review',
      'scan.finished',
    ],
  },
  {
    name: 'Requests and flags',
    types: [
      'request.created',
      'request.decided',
      'request.available',
      'flag.created',
      'flag.resolved',
    ],
  },
]

// TODO: sent once telling people is built.
const PLANNED_EVENTS = ['request.available']

function webhookState(w: Webhook) {
  if (!w.enabled) {
    return 'Paused'
  }
  if (w.failures > 0) {
    return `Failing (${w.failures}×): ${w.last_error ?? 'unknown error'} · ${w.pending} waiting`
  }
  const delivered = w.last_delivered_at
    ? `delivered ${ago(w.last_delivered_at)}`
    : 'nothing delivered yet'
  return `${delivered}${w.pending ? ` · ${w.pending} waiting` : ''}`
}

function eventsText(types: string[]) {
  if (types.length === 0) {
    return 'all events'
  }
  return types.length === 1 ? types[0] : `${types.length} events`
}

function AddWebhook({
  onDone,
  onClose,
}: {
  onDone: (created: NewWebhook) => void
  onClose: () => void
}) {
  const [name, setName] = useState('')
  const [url, setUrl] = useState('')
  const [some, setSome] = useState(false)
  const [types, setTypes] = useState<string[]>([])
  const [error, setError] = useState<string | null>(null)
  const create = async () => {
    setError(null)
    try {
      // None means all of them.
      const event_types = some ? types : []
      onDone(await api.createWebhook({ name, url, event_types }))
    } catch (e) {
      setError((e as Error).message)
    }
  }
  const toggle = (type: string) =>
    setTypes((have) => (have.includes(type) ? have.filter((t) => t !== type) : [...have, type]))
  return (
    <SidePanel title="Add webhook" onClose={onClose}>
      <form
        className={ui.section}
        onSubmit={(e) => {
          e.preventDefault()
          void create()
        }}
      >
        <label className={ui.field}>
          Name
          <input
            className={ui.input}
            data-autofocus
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
        </label>
        <label className={ui.field}>
          URL
          <input
            className={ui.input}
            placeholder="https://example.local/hooks/media-cabinet"
            value={url}
            onChange={(e) => setUrl(e.target.value)}
          />
        </label>
        <fieldset className={`${styles.group} ${styles.choice}`}>
          <legend className="visually-hidden">Events</legend>
          <label className={styles.check}>
            <input type="radio" name="events" checked={!some} onChange={() => setSome(false)} />
            All events
          </label>
          <label className={styles.check}>
            <input type="radio" name="events" checked={some} onChange={() => setSome(true)} />
            Only some
          </label>
        </fieldset>
        {some &&
          EVENTS.map((g) => (
            <fieldset key={g.name} className={styles.group}>
              <legend>{g.name}</legend>
              <div className={styles.events}>
                {g.types.map((t) => {
                  const planned = PLANNED_EVENTS.includes(t)
                  return (
                    <label
                      key={t}
                      className={`${styles.check} ${planned ? styles.planned : ''}`}
                      title={
                        planned ? 'Telling people a request is ready isn’t built yet' : undefined
                      }
                    >
                      <input
                        type="checkbox"
                        disabled={planned}
                        checked={types.includes(t)}
                        onChange={() => toggle(t)}
                      />
                      <code>{t}</code>
                    </label>
                  )
                })}
              </div>
            </fieldset>
          ))}
        {error && (
          <p className={ui.error} role="alert">
            {error}
          </p>
        )}
        <div className={ui.cardFooter}>
          <button type="button" className={ui.button} onClick={onClose}>
            Cancel
          </button>
          <button
            type="submit"
            className={`${ui.button} ${ui.primary}`}
            disabled={!url.trim() || (some && types.length === 0)}
          >
            Add webhook
          </button>
        </div>
      </form>
    </SidePanel>
  )
}

export function Webhooks({ hooks }: { hooks: ApiState<Webhook[]> }) {
  const [adding, setAdding] = useState(false)
  const [created, setCreated] = useState<NewWebhook | null>(null)
  const [tests, setTests] = useState<Record<number, string>>({})
  const [error, setError] = useState<string | null>(null)
  if (hooks.error) {
    return <Failed error={hooks.error} onRetry={hooks.reload} />
  }
  const test = async (id: number) => {
    setTests((t) => ({ ...t, [id]: 'Sending…' }))
    let result: string
    try {
      const r = await api.testWebhook(id)
      result = r.ok ? 'Delivered' : `Failed: ${r.error}`
    } catch (e) {
      result = `Failed: ${(e as Error).message}`
    }
    setTests((t) => ({ ...t, [id]: result }))
  }
  /** Pausing, resuming or deleting, then the list again. */
  const change = (action: () => Promise<unknown>) => {
    setError(null)
    action().then(hooks.reload, (e: Error) => setError(e.message))
  }
  return (
    <section aria-label="Webhooks" className={ui.section}>
      <div className={ui.sectionHead}>
        <p className={ui.muted}>Events are posted in order as JSON. Missed ones are retried.</p>
        <button
          type="button"
          className={`${ui.button} ${ui.primary}`}
          onClick={() => setAdding(true)}
        >
          Add webhook
        </button>
      </div>
      {error && (
        <p className={ui.error} role="alert">
          {error}
        </p>
      )}
      {!hooks.data && <Loading />}
      {hooks.data && hooks.data.length === 0 && <div className={ui.empty}>No webhooks yet.</div>}
      {hooks.data && hooks.data.length > 0 && (
        <ul className={ui.rows}>
          {hooks.data.map((w) => (
            <li key={w.id} className={ui.listRow}>
              <div className={ui.grow}>
                <b>{w.name || w.url}</b>
                <span className={ui.muted}>
                  <code>{w.url}</code> ·{' '}
                  <span title={w.event_types.join(', ') || undefined}>
                    {eventsText(w.event_types)}
                  </span>
                </span>
                <span className={w.enabled && w.failures > 0 ? ui.error : ui.muted}>
                  {webhookState(w)}
                </span>
                {tests[w.id] && (
                  <span className={ui.muted} role="status">
                    Test: {tests[w.id]}
                  </span>
                )}
              </div>
              <div className={`${ui.row} ${styles.actions}`}>
                <button
                  type="button"
                  className={`${ui.button} ${ui.small}`}
                  aria-label={`Test ${w.name || w.url}`}
                  onClick={() => test(w.id)}
                >
                  Test
                </button>
                <ActionMenu
                  small
                  label="⋯"
                  name={`More for ${w.name || w.url}`}
                  actions={[
                    {
                      label: w.enabled ? 'Pause' : 'Resume',
                      onClick: () => change(() => api.updateWebhook(w.id, { enabled: !w.enabled })),
                    },
                    {
                      label: 'Delete',
                      danger: true,
                      onClick: () => {
                        if (window.confirm(`Delete the webhook to ${w.url}?`)) {
                          change(() => api.deleteWebhook(w.id))
                        }
                      },
                    },
                  ]}
                />
              </div>
            </li>
          ))}
        </ul>
      )}
      {adding && (
        <AddWebhook
          onClose={() => setAdding(false)}
          onDone={(hook) => {
            setAdding(false)
            setCreated(hook)
            void hooks.reload()
          }}
        />
      )}
      {created && (
        <SecretPanel
          title={created.name || created.url}
          label="Signing secret"
          value={created.secret}
          onDone={() => setCreated(null)}
        >
          <p className={ui.muted}>
            Each post has <code>X-Cabinet-Signature: sha256=…</code>, the HMAC of its body with this
            secret.
          </p>
        </SecretPanel>
      )}
    </section>
  )
}
