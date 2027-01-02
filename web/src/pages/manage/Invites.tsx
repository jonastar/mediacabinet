import { useState } from 'react'
import { api, type Invite, type NewLink } from '../../api/client'
import type { ApiState } from '../../api/useApi'
import { Link } from '../../components/Link'
import { Failed } from '../../components/Status'
import settings from '../Settings.module.css'
import { SecretPanel } from './Secret'
import { SidePanel } from './ui'
import ui from './ui.module.css'

/** `in 7 days`, `in 5 hours`, or `expired`. */
function expiry(at: number, now = Date.now() / 1000) {
  const hours = Math.round((at - now) / 3600)
  if (at <= now) {
    return 'expired'
  }
  if (hours < 1) {
    return 'expires within the hour'
  }
  const days = Math.round(hours / 24)
  if (hours < 24) {
    return `expires in ${hours} ${hours === 1 ? 'hour' : 'hours'}`
  }
  return `expires in ${days} ${days === 1 ? 'day' : 'days'}`
}

/** A link to pass on, shown once. */
export function LinkPanel({
  title,
  link,
  onDone,
}: {
  title: string
  link: NewLink
  onDone: () => void
}) {
  return (
    <SecretPanel title={title} label="Link" value={link.url} onDone={onDone}>
      <p className={ui.muted}>Works once, and {expiry(link.expires_at)}.</p>
      {!link.public_address && (
        <p className={ui.muted}>
          The link starts with the address you're using now. If they can't reach that, set the
          server's public address in <Link to="/manage/general">General</Link> and make a new link.
        </p>
      )}
    </SecretPanel>
  )
}

/** Names someone, then shows the link to send them. */
export function InvitePanel({ onMade, onClose }: { onMade: () => void; onClose: () => void }) {
  const [name, setName] = useState('')
  const [message, setMessage] = useState('')
  const [link, setLink] = useState<NewLink | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  if (link) {
    return <LinkPanel title={`Invite for ${name.trim()}`} link={link} onDone={onClose} />
  }
  const create = async () => {
    setBusy(true)
    setError(null)
    try {
      setLink(await api.createInvite(name, message.trim() || undefined))
      onMade()
    } catch (e) {
      setError((e as Error).message)
    } finally {
      setBusy(false)
    }
  }
  return (
    <SidePanel title="Invite someone" onClose={onClose}>
      <form
        className={ui.section}
        onSubmit={(e) => {
          e.preventDefault()
          create()
        }}
      >
        <label className={ui.field}>
          Username
          <input
            className={ui.input}
            autoComplete="off"
            data-autofocus
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
          <span className={ui.hint}>They can change it when they sign up.</span>
        </label>
        <label className={ui.field}>
          Message (optional)
          <textarea
            className={ui.input}
            rows={4}
            maxLength={1000}
            value={message}
            onChange={(e) => setMessage(e.target.value)}
          />
          <span className={ui.hint}>They'll see it when they open the link.</span>
        </label>
        <p className={ui.muted}>They'll see every library.</p>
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
            disabled={busy || !name.trim()}
          >
            Create link
          </button>
        </div>
      </form>
    </SidePanel>
  )
}

/** Invites nobody has used yet. Nothing when there are none. */
export function OpenInvites({ invites }: { invites: ApiState<Invite[]> }) {
  const [error, setError] = useState<string | null>(null)
  if (invites.error) {
    return <Failed error={invites.error} onRetry={invites.reload} />
  }
  if (!invites.data?.length) {
    return null
  }
  const revoke = async (id: number) => {
    setError(null)
    try {
      await api.revokeInvite(id)
    } catch (e) {
      setError((e as Error).message)
    }
    invites.reload()
  }
  return (
    <section aria-labelledby="invites" className={ui.section}>
      <h2 id="invites">Invites not used yet</h2>
      {error && (
        <p className={ui.error} role="alert">
          {error}
        </p>
      )}
      <ul className={settings.list}>
        {invites.data.map((i) => {
          const expires = expiry(i.expires_at)
          const expired = expires === 'expired'
          return (
            <li key={i.id} className={settings.item}>
              <span className={settings.itemText}>
                <b>{i.name}</b>
                <span className={settings.muted}>
                  {[i.created_by && `from ${i.created_by}`, expires].filter(Boolean).join(' · ')}
                </span>
              </span>
              <button
                type="button"
                className={settings.button}
                aria-label={`${expired ? 'Remove' : 'Revoke'} the invite for ${i.name}`}
                onClick={() => revoke(i.id)}
              >
                {expired ? 'Remove' : 'Revoke'}
              </button>
            </li>
          )
        })}
      </ul>
    </section>
  )
}
