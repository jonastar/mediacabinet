import { useState } from 'react'
import { api, type ApiKey, type NewApiKey } from '../../api/client'
import { type ApiState, useApi } from '../../api/useApi'
import { Failed } from '../../components/Status'
import { Segmented } from '../../components/Segmented'
import { ago } from '../../lib/format'
import { CopyField, SidePanel } from './ui'
import ui from './ui.module.css'

const ARR_KEY_NAME = 'Sonarr & Radarr'

type App = 'sonarr' | 'radarr'

/** Where each app takes the list of what's wanted. */
const LISTS: Record<App, { where: string; what: string; path: string }> = {
  sonarr: {
    where: 'Import Lists → Custom List',
    what: 'Tells Sonarr which shows are wanted.',
    path: 'sonarr-list',
  },
  radarr: {
    where: 'Lists → Radarr List (or StevenLu Custom)',
    what: 'Tells Radarr which movies are wanted.',
    path: 'radarr-list',
  },
}

/** The URLs to paste into Sonarr and Radarr, with a key filled in while it's known. */
function ArrPanel({
  keys,
  created,
  onCreated,
  onClose,
}: {
  keys: ApiState<ApiKey[]>
  created: NewApiKey | null
  onCreated: (key: NewApiKey) => void
  onClose: () => void
}) {
  const [app, setApp] = useState<App>('sonarr')
  const [picked, setPicked] = useState('')
  const [error, setError] = useState<string | null>(null)
  // Sonarr and Radarr call the public address, when one is set.
  const server = useApi('server-settings', api.serverSettings)
  const origin = server.data?.public_url ?? window.location.origin
  // Only a key made just now can be filled in: secrets aren't kept.
  const choice = picked || (created ? String(created.id) : '')
  const secret = created && choice === String(created.id) ? created.secret : 'YOUR_KEY'
  const url = (path: string) => `${origin}/api/arr/${path}?apikey=${encodeURIComponent(secret)}`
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
  let note = 'Create a key to have it filled into the URLs.'
  if (secret !== 'YOUR_KEY') {
    note = 'Copy the URLs for both apps now: the key won’t be shown again.'
  } else if (choice) {
    note =
      'Keys are only shown when they’re made, so put this one in place of YOUR_KEY, or create a new one to have it filled in.'
  }
  const list = LISTS[app]
  return (
    <SidePanel title="Sonarr & Radarr" onClose={onClose}>
      <label className={ui.field}>
        API key
        <select className={ui.select} value={choice} onChange={(e) => void choose(e.target.value)}>
          <option value="">Choose a key…</option>
          {keys.data?.map((k) => (
            <option key={k.id} value={k.id}>
              {k.name} ({k.prefix}…)
            </option>
          ))}
          <option value="new">Create a key for Sonarr & Radarr…</option>
        </select>
      </label>
      <p className={secret === 'YOUR_KEY' ? ui.muted : ui.hint}>{note}</p>
      {error && (
        <p className={ui.error} role="alert">
          {error}
        </p>
      )}
      <Segmented
        label="App"
        variant="box"
        options={[
          { value: 'sonarr', label: 'Sonarr' },
          { value: 'radarr', label: 'Radarr' },
        ]}
        value={app}
        onChange={setApp}
      />
      <div className={ui.field}>
        <b className={ui.value}>{list.where}</b>
        {list.what}
        <CopyField value={url(list.path)} />
      </div>
      <div className={ui.field}>
        <b className={ui.value}>Connect → Webhook (POST)</b>
        Rescans after an import, upgrade, rename or delete.
        <CopyField value={url('webhook')} />
      </div>
    </SidePanel>
  )
}

export function ArrSetup({ keys }: { keys: ApiState<ApiKey[]> }) {
  const [open, setOpen] = useState(false)
  // Kept while on this tab, so closing the panel doesn't lose it.
  const [created, setCreated] = useState<NewApiKey | null>(null)
  if (keys.error) {
    return <Failed error={keys.error} onRetry={keys.reload} />
  }
  // Goes by when a key named for either was last used.
  const arr = keys.data?.filter((k) => /sonarr|radarr/i.test(k.name)) ?? []
  const used = arr.reduce((t, k) => Math.max(t, k.last_used_at ?? 0), 0)
  return (
    <section aria-labelledby="apps-title" className={ui.section}>
      <h2 id="apps-title">Apps</h2>
      <div className={`${ui.rows} ${ui.listRow}`}>
        <div className={ui.grow}>
          <b>Sonarr & Radarr</b>
          {keys.data && (
            <span className={ui.muted}>
              {used ? (
                <span className={ui.ok}>Last heard from {ago(used)}</span>
              ) : (
                'Not connected yet'
              )}
            </span>
          )}
        </div>
        <button
          type="button"
          className={`${ui.button} ${ui.small}`}
          aria-label="Set up Sonarr and Radarr"
          onClick={() => setOpen(true)}
        >
          Set up
        </button>
      </div>
      {open && (
        <ArrPanel
          keys={keys}
          created={created}
          onCreated={(key) => {
            setCreated(key)
            void keys.reload()
          }}
          onClose={() => setOpen(false)}
        />
      )}
    </section>
  )
}
