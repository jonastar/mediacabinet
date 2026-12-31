import { type ReactNode, useId, useState } from 'react'
import { api, type NewPlugin, type Plugin, type PluginSetting } from '../../api/client'
import { useApi } from '../../api/useApi'
import { Failed, Loading } from '../../components/Status'
import { ago } from '../../lib/format'
import { usePoll } from '../../lib/poll'
import styles from '../Settings.module.css'
import { Secret } from './Secret'
import { CopyField, SectionCard, SidePanel } from './ui'
import ui from './ui.module.css'

/** Connecting has no event, so the list is read again this often. */
const POLL_MS = 5000

function status(p: Plugin) {
  const version = p.about ? `${p.about.name} ${p.about.version} · ` : ''
  if (p.connected) {
    return `${version}connected`
  }
  if (p.last_connected_at) {
    return `${version}not connected, last seen ${ago(p.last_connected_at)}`
  }
  return 'Never connected'
}

function ErrorText({ children }: { children: ReactNode }) {
  return (
    <p className={ui.error} role="alert">
      {children}
    </p>
  )
}

function SettingInput({
  field,
  value,
  secretSet,
  disabled,
  describedBy,
  onChange,
}: {
  field: PluginSetting
  value: unknown
  secretSet: boolean
  disabled: boolean
  describedBy?: string
  onChange: (value: unknown) => void
}) {
  const shared = { disabled, 'aria-describedby': describedBy, 'aria-invalid': !!describedBy }
  switch (field.type) {
    case 'switch':
      return (
        <input
          type="checkbox"
          checked={value === true}
          {...shared}
          onChange={(e) => onChange(e.target.checked)}
        />
      )
    case 'choice':
      return (
        <select
          className={ui.select}
          value={(value as string | null) ?? ''}
          {...shared}
          onChange={(e) => onChange(e.target.value || null)}
        >
          {(value == null || (!field.required && field.default == null)) && (
            <option value="">Not set</option>
          )}
          {field.options?.map((o) => (
            <option key={o.value} value={o.value}>
              {o.label}
            </option>
          ))}
        </select>
      )
    case 'number':
      return (
        <input
          type="number"
          step="any"
          className={ui.input}
          value={(value as number | null) ?? ''}
          {...shared}
          onChange={(e) => onChange(e.target.value === '' ? null : e.target.valueAsNumber)}
        />
      )
    default:
      return (
        <input
          type={field.type === 'secret' ? 'password' : 'text'}
          autoComplete={field.type === 'secret' ? 'new-password' : 'off'}
          className={ui.input}
          placeholder={secretSet ? 'Set; type to replace it' : undefined}
          value={(value as string | null) ?? ''}
          {...shared}
          onChange={(e) => onChange(e.target.value)}
        />
      )
  }
}

/** The settings the plugin says it has. Only what was changed is sent. */
function Settings({ plugin, onSaved }: { plugin: Plugin; onSaved: () => Promise<void> }) {
  const id = useId()
  const [draft, setDraft] = useState<Record<string, unknown>>({})
  const [errors, setErrors] = useState<Record<string, string>>({})
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [saved, setSaved] = useState(false)
  if (plugin.setting_fields.length === 0) {
    return null
  }
  const set = (key: string, value: unknown) => {
    setSaved(false)
    setDraft((d) => ({ ...d, [key]: value }))
  }
  const save = async () => {
    setBusy(true)
    setError(null)
    try {
      const result = await api.setPluginSettings(plugin.id, draft)
      setErrors(result.errors)
      if (result.saved) {
        await onSaved()
        setDraft({})
        setSaved(true)
      }
    } catch (e) {
      setError((e as Error).message)
    } finally {
      setBusy(false)
    }
  }
  const disabled = !plugin.connected || busy
  // The plugin may name one it doesn't have.
  const other = Object.entries(errors).filter(
    ([key]) => !plugin.setting_fields.some((f) => f.key === key),
  )
  return (
    <form
      className={ui.section}
      onSubmit={(e) => {
        e.preventDefault()
        void save()
      }}
    >
      <h2>Settings</h2>
      {!plugin.connected && (
        <p className={ui.hint}>These can be changed while the plugin is connected.</p>
      )}
      {plugin.setting_fields.map((f) => {
        const wrong = errors[f.key]
        const secretSet = plugin.secrets_set.includes(f.key) && draft[f.key] !== null
        const input = (
          <SettingInput
            field={f}
            value={f.key in draft ? draft[f.key] : plugin.settings[f.key]}
            secretSet={secretSet}
            disabled={disabled}
            describedBy={wrong ? `${id}-${f.key}` : undefined}
            onChange={(value) => set(f.key, value)}
          />
        )
        return (
          <div key={f.key} className={ui.field}>
            {f.type === 'switch' ? (
              <label className={ui.check}>
                {input}
                <span>{f.label}</span>
              </label>
            ) : (
              <label className={ui.field}>
                {f.label}
                {f.required ? ' (required)' : ''}
                {input}
              </label>
            )}
            {f.type === 'secret' && secretSet && !f.required && (
              <button
                type="button"
                className={ui.textButton}
                style={{ alignSelf: 'flex-start' }}
                disabled={disabled}
                onClick={() => set(f.key, null)}
              >
                Clear
              </button>
            )}
            {f.help && <p className={ui.muted}>{f.help}</p>}
            {wrong && (
              <p id={`${id}-${f.key}`} className={ui.error} role="alert">
                {wrong}
              </p>
            )}
          </div>
        )
      })}
      {other.map(([key, text]) => (
        <ErrorText key={key}>
          {key}: {text}
        </ErrorText>
      ))}
      {error && <ErrorText>{error}</ErrorText>}
      <div className={ui.cardFooter}>
        {saved && (
          <span className={ui.muted} role="status">
            Saved
          </span>
        )}
        <button
          type="submit"
          className={`${ui.button} ${ui.primary}`}
          disabled={disabled || Object.keys(draft).length === 0}
        >
          {busy ? 'Saving…' : 'Save'}
        </button>
      </div>
    </form>
  )
}

function PluginPanel({
  plugin,
  reload,
  onToken,
  onClose,
}: {
  plugin: Plugin
  reload: () => Promise<void>
  onToken: (renewed: NewPlugin) => void
  onClose: () => void
}) {
  const [error, setError] = useState<string | null>(null)
  /** Runs a change and reads the plugin again; false if it failed. */
  const attempt = async (action: () => Promise<unknown>) => {
    setError(null)
    try {
      await action()
      await reload()
      return true
    } catch (e) {
      setError((e as Error).message)
      return false
    }
  }
  return (
    <SidePanel title={plugin.name} onClose={onClose}>
      <p className={ui.muted}>{status(plugin)}</p>
      {plugin.about?.url && (
        <a href={plugin.about.url} target="_blank" rel="noreferrer" className={ui.textButton}>
          Open its own page
        </a>
      )}
      {error && <ErrorText>{error}</ErrorText>}
      <Settings plugin={plugin} onSaved={reload} />
      <div className={ui.row}>
        <button
          type="button"
          className={ui.button}
          onClick={async () => {
            if (window.confirm(`Make a new token for ${plugin.name}? The old one stops working.`)) {
              await attempt(async () => onToken(await api.renewPluginToken(plugin.id)))
            }
          }}
        >
          New token
        </button>
        <button
          type="button"
          className={`${ui.button} ${ui.danger}`}
          onClick={async () => {
            if (window.confirm(`Remove ${plugin.name} and its settings?`)) {
              if (await attempt(() => api.removePlugin(plugin.id))) {
                onClose()
              }
            }
          }}
        >
          Remove plugin
        </button>
      </div>
    </SidePanel>
  )
}

export function Plugins() {
  const plugins = useApi('plugins', api.plugins)
  usePoll(plugins.reload, POLL_MS)
  const server = useApi('server-settings', api.serverSettings)
  const [adding, setAdding] = useState(false)
  const [name, setName] = useState('')
  const [created, setCreated] = useState<NewPlugin | null>(null)
  const [openId, setOpenId] = useState<number | null>(null)
  const [error, setError] = useState<string | null>(null)
  if (plugins.error && !plugins.data) {
    return <Failed error={plugins.error} onRetry={plugins.reload} />
  }
  const add = async () => {
    setError(null)
    try {
      setCreated(await api.addPlugin(name))
      setName('')
      setAdding(false)
      await plugins.reload()
    } catch (e) {
      setError((e as Error).message)
    }
  }
  const open = plugins.data?.find((p) => p.id === openId)
  return (
    <SectionCard
      id="plugins"
      title="Plugins"
      description="Programs you run yourself that connect to this server."
      aside={
        !adding && (
          <button
            type="button"
            className={`${ui.button} ${ui.primary}`}
            onClick={() => setAdding(true)}
          >
            Add plugin
          </button>
        )
      }
    >
      {adding && (
        <form
          className={ui.row}
          onSubmit={(e) => {
            e.preventDefault()
            void add()
          }}
        >
          <input
            className={styles.input}
            aria-label="Plugin name"
            placeholder="Name"
            // oxlint-disable-next-line jsx-a11y/no-autofocus -- just asked for
            autoFocus
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
          <button type="submit" className={`${ui.button} ${ui.primary}`} disabled={!name.trim()}>
            Add
          </button>
          <button type="button" className={ui.button} onClick={() => setAdding(false)}>
            Cancel
          </button>
        </form>
      )}
      {error && <ErrorText>{error}</ErrorText>}
      {created && (
        <>
          <Secret
            key={created.token}
            label={`Token for ${created.plugin.name}.`}
            value={created.token}
            onDone={() => setCreated(null)}
          />
          <div className={ui.field}>
            The server’s address, which the plugin needs too
            <CopyField value={server.data?.public_url ?? window.location.origin} />
          </div>
        </>
      )}
      {!plugins.data && <Loading />}
      {plugins.data && plugins.data.length === 0 && <div className={ui.empty}>No plugins yet.</div>}
      {plugins.data && plugins.data.length > 0 && (
        <ul className={styles.list}>
          {plugins.data.map((p) => (
            <li key={p.id} className={styles.item}>
              <span className={styles.itemText}>
                <b>{p.name}</b>
                <span className={styles.muted}>{status(p)}</span>
              </span>
              <span className={styles.row}>
                <button
                  type="button"
                  className={styles.button}
                  aria-label={`Set up ${p.name}`}
                  onClick={() => setOpenId(p.id)}
                >
                  Set up
                </button>
              </span>
            </li>
          ))}
        </ul>
      )}
      {open && (
        <PluginPanel
          key={open.id}
          plugin={open}
          reload={plugins.reload}
          onToken={(renewed) => {
            // The token is shown on the page, under the panel.
            setCreated(renewed)
            setOpenId(null)
          }}
          onClose={() => setOpenId(null)}
        />
      )}
    </SectionCard>
  )
}
