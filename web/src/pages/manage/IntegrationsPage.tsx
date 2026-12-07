import { useState } from 'react'
import { api, type ApiKey, type NewApiKey, type NewWebhook, type Webhook } from '../../api/client'
import { type ApiState, useApi } from '../../api/useApi'
import { Failed, Loading } from '../../components/Status'
import { ago } from '../../lib/format'
import styles from '../Settings.module.css'
import { CopyField, ManageFrame, Pill, SectionCard, SidePanel } from './ui'
import ui from './ui.module.css'

/** A secret shown once, with a copy button. */
function Secret({ label, value, onDone }: { label: string; value: string; onDone: () => void }) {
  const [copied, setCopied] = useState(false)
  return (
    <div className={styles.secret} role="status">
      <p className={styles.muted}>{label} It won't be shown again.</p>
      <code className={styles.code}>{value}</code>
      <div className={styles.row}>
        <button
          type="button"
          className={styles.button}
          onClick={() => navigator.clipboard?.writeText(value).then(() => setCopied(true))}
        >
          {copied ? 'Copied' : 'Copy'}
        </button>
        <button type="button" className={styles.button} onClick={onDone}>
          Done
        </button>
      </div>
    </div>
  )
}

const ARR_KEY_NAME = 'Sonarr & Radarr'

/** The URLs to paste into Sonarr and Radarr, with a key filled in while it's known. */
function ArrSetup({
  keys,
  created,
  onCreated,
}: {
  keys: ApiState<ApiKey[]>
  created: NewApiKey | null
  onCreated: (key: NewApiKey) => void
}) {
  const [picked, setPicked] = useState('')
  const [error, setError] = useState<string | null>(null)
  // Sonarr and Radarr call the public address, when one is set.
  const server = useApi('server-settings', api.serverSettings)
  const origin = server.data?.public_url ?? window.location.origin
  // Only a key made just now can be filled in: secrets aren't kept.
  const choice = picked || (created ? String(created.id) : '')
  const secret = created && choice === String(created.id) ? created.secret : 'YOUR_KEY'
  const url = (path: string) => `${origin}/api/arr/${path}?apikey=${encodeURIComponent(secret)}`
  const rows = [
    ['Sonarr → Import Lists → Custom List', url('sonarr-list')],
    ['Radarr → Lists → Radarr List (or StevenLu Custom)', url('radarr-list')],
    ['Sonarr / Radarr → Connect → Webhook (POST)', url('webhook')],
  ]
  const choose = async (value: string) => {
    if (value !== 'new') {
      setPicked(value)
      return
    }
    setError(null)
    try {
      const key = await api.createApiKey(ARR_KEY_NAME)
      onCreated(key)
      setPicked(String(key.id))
    } catch (e) {
      setError((e as Error).message)
    }
  }
  const arr = keys.data?.filter((k) => /sonarr|radarr/i.test(k.name)) ?? []
  const used = arr.reduce((t, k) => Math.max(t, k.last_used_at ?? 0), 0)
  return (
    <SectionCard
      id="arr"
      title="Sonarr & Radarr"
      description="No plugins needed. The lists tell them what’s wanted; the webhook tells Media Cabinet to rescan when they import, upgrade, rename or delete."
      aside={
        used ? (
          <Pill tone="green">Last heard from {ago(used)}</Pill>
        ) : (
          <Pill title="Goes by when a key named for Sonarr or Radarr was last used">
            Not connected yet
          </Pill>
        )
      }
    >
      <label className={ui.field}>
        The URLs below use this key
        <select
          className={ui.select}
          style={{ alignSelf: 'flex-start', maxWidth: '100%' }}
          value={choice}
          onChange={(e) => choose(e.target.value)}
        >
          <option value="">Choose a key…</option>
          {keys.data?.map((k) => (
            <option key={k.id} value={k.id}>
              {k.name} ({k.prefix}…)
            </option>
          ))}
          <option value="new">Create a key for Sonarr & Radarr…</option>
        </select>
      </label>
      <p className={ui.muted}>
        {secret !== 'YOUR_KEY'
          ? 'The key is filled into every URL, so you can copy and paste. Copy them now: it won’t be shown again.'
          : choice
            ? 'Keys are only shown when they’re made, so put this one in place of YOUR_KEY, or create a new one to have it filled in.'
            : 'Create a key to have it filled into every URL.'}
      </p>
      {error && (
        <p className={ui.error} role="alert">
          {error}
        </p>
      )}
      {rows.map(([where, value]) => (
        <div key={where} className={ui.field}>
          <b>{where}</b>
          <CopyField value={value} />
        </div>
      ))}
    </SectionCard>
  )
}

function ApiKeys({ keys }: { keys: ApiState<ApiKey[]> }) {
  const [adding, setAdding] = useState(false)
  const [name, setName] = useState('')
  const [created, setCreated] = useState<NewApiKey | null>(null)
  const [error, setError] = useState<string | null>(null)
  if (keys.error) {
    return <Failed error={keys.error} onRetry={keys.reload} />
  }
  const create = async () => {
    setError(null)
    try {
      setCreated(await api.createApiKey(name))
      setName('')
      setAdding(false)
      keys.reload()
    } catch (e) {
      setError((e as Error).message)
    }
  }
  return (
    <SectionCard
      id="keys"
      title="API keys"
      description={
        <>
          Send as an <code>X-Api-Key</code> header or <code>?apikey=</code>.
        </>
      }
      aside={
        !adding && (
          <button
            type="button"
            className={`${ui.button} ${ui.primary}`}
            onClick={() => setAdding(true)}
          >
            Create key
          </button>
        )
      }
    >
      {adding && (
        <form
          className={ui.row}
          onSubmit={(e) => {
            e.preventDefault()
            create()
          }}
        >
          <input
            className={styles.input}
            aria-label="Key name"
            placeholder="What it’s for, e.g. Sonarr"
            // oxlint-disable-next-line jsx-a11y/no-autofocus -- just asked for
            autoFocus
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
          <button type="submit" className={`${ui.button} ${ui.primary}`} disabled={!name.trim()}>
            Create
          </button>
          <button type="button" className={ui.button} onClick={() => setAdding(false)}>
            Cancel
          </button>
        </form>
      )}
      {error && (
        <p className={ui.error} role="alert">
          {error}
        </p>
      )}
      {created && (
        <Secret
          label={`Key for ${created.name}.`}
          value={created.secret}
          onDone={() => setCreated(null)}
        />
      )}
      {!keys.data && <Loading />}
      {keys.data && keys.data.length === 0 && (
        <div className={ui.empty}>
          No keys yet. Each key gets a name, like “Sonarr”, so you know what to revoke.
        </div>
      )}
      {keys.data && keys.data.length > 0 && (
        <ul className={styles.list}>
          {keys.data.map((k) => (
            <li key={k.id} className={styles.item}>
              <span className={styles.itemText}>
                <b>{k.name}</b>
                <span className={styles.muted}>
                  <code>{k.prefix}…</code> ·{' '}
                  {k.last_used_at ? `used ${ago(k.last_used_at)}` : 'never used'}
                </span>
              </span>
              <button
                type="button"
                className={`${styles.button} ${styles.danger}`}
                onClick={() => {
                  if (window.confirm(`Revoke the key for ${k.name}?`)) {
                    setError(null)
                    api.revokeApiKey(k.id).then(keys.reload, (e: Error) => setError(e.message))
                  }
                }}
              >
                Revoke
              </button>
            </li>
          ))}
        </ul>
      )}
    </SectionCard>
  )
}

const COMMON_EVENTS = [
  'item.wanted',
  'item.unwanted',
  'file.added',
  'file.missing',
  'file.upgraded',
  'link.created',
  'match.needs_review',
  'status.changed',
  'scan.finished',
]

// TODO: sent once requests and flags are built.
const PLANNED_EVENTS = [
  'request.created',
  'request.approved',
  'request.declined',
  'request.available',
  'flag.created',
  'flag.resolved',
  'flag.dismissed',
]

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

function AddWebhook({
  onDone,
  onClose,
}: {
  onDone: (created: NewWebhook) => void
  onClose: () => void
}) {
  const [draft, setDraft] = useState({ name: '', url: '', types: [] as string[] })
  const [error, setError] = useState<string | null>(null)
  const create = async () => {
    setError(null)
    try {
      onDone(
        await api.createWebhook({ name: draft.name, url: draft.url, event_types: draft.types }),
      )
    } catch (e) {
      setError((e as Error).message)
    }
  }
  const toggle = (type: string) =>
    setDraft((d) => ({
      ...d,
      types: d.types.includes(type) ? d.types.filter((t) => t !== type) : [...d.types, type],
    }))
  return (
    <SidePanel title="Add webhook" onClose={onClose}>
      <form
        className={ui.section}
        onSubmit={(e) => {
          e.preventDefault()
          create()
        }}
      >
        <label className={ui.field}>
          Name
          <input
            className={ui.input}
            value={draft.name}
            onChange={(e) => setDraft({ ...draft, name: e.target.value })}
          />
        </label>
        <label className={ui.field}>
          URL
          <input
            className={ui.input}
            placeholder="https://example.local/hooks/media-cabinet"
            value={draft.url}
            onChange={(e) => setDraft({ ...draft, url: e.target.value })}
          />
        </label>
        <fieldset className={styles.types}>
          <legend className={styles.muted}>Events (none ticked: all of them)</legend>
          {COMMON_EVENTS.map((t) => (
            <label key={t} className={styles.check}>
              <input type="checkbox" checked={draft.types.includes(t)} onChange={() => toggle(t)} />
              <code>{t}</code>
            </label>
          ))}
          {PLANNED_EVENTS.map((t) => (
            <label
              key={t}
              className={styles.check}
              style={{ opacity: 0.5 }}
              title="Requests and flags aren’t built yet"
            >
              <input type="checkbox" disabled />
              <code>{t}</code>
            </label>
          ))}
        </fieldset>
        {error && (
          <p className={ui.error} role="alert">
            {error}
          </p>
        )}
        <div className={ui.cardFooter}>
          <button type="button" className={ui.button} onClick={onClose}>
            Cancel
          </button>
          <button type="submit" className={`${ui.button} ${ui.primary}`} disabled={!draft.url}>
            Add webhook
          </button>
        </div>
      </form>
    </SidePanel>
  )
}

function Webhooks() {
  const hooks = useApi('webhooks', api.webhooks)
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
    <SectionCard
      id="hooks"
      title="Webhooks"
      description={
        <>
          Events are posted in order as JSON, signed with <code>X-Cabinet-Signature: sha256=…</code>{' '}
          (HMAC of the body with the webhook’s secret). Missed events are retried; nothing is
          skipped.
        </>
      }
      aside={
        <button
          type="button"
          className={`${ui.button} ${ui.primary}`}
          onClick={() => setAdding(true)}
        >
          Add webhook
        </button>
      }
    >
      {created && (
        <Secret
          label={`Signing secret for ${created.url}.`}
          value={created.secret}
          onDone={() => setCreated(null)}
        />
      )}
      {error && (
        <p className={ui.error} role="alert">
          {error}
        </p>
      )}
      {!hooks.data && <Loading />}
      {hooks.data && hooks.data.length === 0 && <div className={ui.empty}>No webhooks yet.</div>}
      {hooks.data && hooks.data.length > 0 && (
        <ul className={styles.list}>
          {hooks.data.map((w) => (
            <li key={w.id} className={styles.item}>
              <span className={styles.itemText}>
                <b>{w.name || w.url}</b>
                <span className={styles.muted}>
                  <code>{w.url}</code> ·{' '}
                  {w.event_types.length ? w.event_types.join(', ') : 'all events'}
                </span>
                <span className={w.failures > 0 ? styles.warning : styles.muted}>
                  {webhookState(w)}
                </span>
                {tests[w.id] && <span className={styles.muted}>Test: {tests[w.id]}</span>}
              </span>
              <span className={styles.row}>
                <button type="button" className={styles.button} onClick={() => test(w.id)}>
                  Test
                </button>
                <button
                  type="button"
                  className={styles.button}
                  onClick={() => change(() => api.updateWebhook(w.id, { enabled: !w.enabled }))}
                >
                  {w.enabled ? 'Pause' : 'Resume'}
                </button>
                <button
                  type="button"
                  className={`${styles.button} ${styles.danger}`}
                  onClick={() => {
                    if (window.confirm(`Delete the webhook to ${w.url}?`)) {
                      change(() => api.deleteWebhook(w.id))
                    }
                  }}
                >
                  Delete
                </button>
              </span>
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
            hooks.reload()
          }}
        />
      )}
    </SectionCard>
  )
}

/** Connections to other tools. */
export function IntegrationsPage() {
  const keys = useApi('api-keys', api.apiKeys)
  const [arrKey, setArrKey] = useState<NewApiKey | null>(null)
  return (
    <ManageFrame title="Integrations" subtitle="Connections to other tools.">
      <ArrSetup
        keys={keys}
        created={arrKey}
        onCreated={(key) => {
          setArrKey(key)
          keys.reload()
        }}
      />
      <ApiKeys keys={keys} />
      <Webhooks />
    </ManageFrame>
  )
}
