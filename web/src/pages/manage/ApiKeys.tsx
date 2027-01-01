import { useState } from 'react'
import { api, type ApiKey, type NewApiKey } from '../../api/client'
import type { ApiState } from '../../api/useApi'
import { Failed, Loading } from '../../components/Status'
import { ago } from '../../lib/format'
import { SecretPanel } from './Secret'
import { SidePanel } from './ui'
import ui from './ui.module.css'

function CreateKey({
  onDone,
  onClose,
}: {
  onDone: (created: NewApiKey) => void
  onClose: () => void
}) {
  const [name, setName] = useState('')
  const [error, setError] = useState<string | null>(null)
  const create = async () => {
    setError(null)
    try {
      onDone(await api.createApiKey(name))
    } catch (e) {
      setError((e as Error).message)
    }
  }
  return (
    <SidePanel title="Create key" onClose={onClose}>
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
            placeholder="What it’s for, e.g. Sonarr"
            data-autofocus
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
        </label>
        {error && (
          <p className={ui.error} role="alert">
            {error}
          </p>
        )}
        <div className={ui.cardFooter}>
          <button type="button" className={ui.button} onClick={onClose}>
            Cancel
          </button>
          <button type="submit" className={`${ui.button} ${ui.primary}`} disabled={!name.trim()}>
            Create key
          </button>
        </div>
      </form>
    </SidePanel>
  )
}

export function ApiKeys({ keys }: { keys: ApiState<ApiKey[]> }) {
  const [adding, setAdding] = useState(false)
  const [created, setCreated] = useState<NewApiKey | null>(null)
  const [error, setError] = useState<string | null>(null)
  if (keys.error) {
    return <Failed error={keys.error} onRetry={keys.reload} />
  }
  return (
    <section aria-label="API keys" className={ui.section}>
      <div className={ui.sectionHead}>
        <p className={ui.muted}>
          Send as an <code>X-Api-Key</code> header or <code>?apikey=</code>.
        </p>
        <button
          type="button"
          className={`${ui.button} ${ui.primary}`}
          onClick={() => setAdding(true)}
        >
          Create key
        </button>
      </div>
      {error && (
        <p className={ui.error} role="alert">
          {error}
        </p>
      )}
      {!keys.data && <Loading />}
      {keys.data && keys.data.length === 0 && <div className={ui.empty}>No keys yet.</div>}
      {keys.data && keys.data.length > 0 && (
        <ul className={ui.rows}>
          {keys.data.map((k) => (
            <li key={k.id} className={ui.listRow}>
              <div className={ui.grow}>
                <b>{k.name}</b>
                <span className={ui.muted}>
                  <code>{k.prefix}…</code> ·{' '}
                  {k.last_used_at ? `used ${ago(k.last_used_at)}` : 'never used'}
                </span>
              </div>
              <button
                type="button"
                className={`${ui.button} ${ui.small} ${ui.danger}`}
                aria-label={`Revoke ${k.name}`}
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
      {adding && (
        <CreateKey
          onClose={() => setAdding(false)}
          onDone={(key) => {
            setAdding(false)
            setCreated(key)
            void keys.reload()
          }}
        />
      )}
      {created && (
        <SecretPanel
          title={created.name}
          label="Key"
          value={created.secret}
          onDone={() => setCreated(null)}
        />
      )}
    </section>
  )
}
