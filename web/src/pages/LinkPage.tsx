import { type FormEvent, useEffect, useState, useSyncExternalStore } from 'react'
import { api, type LinkInfo } from '../api/client'
import { AccountName } from '../components/AccountName'
import { holdInvite } from '../lib/invite'
import { navigate } from '../lib/router'
import { type Session, signedIn, signOut } from '../lib/session'
import { Card, Field } from './AuthPage'
import styles from './AuthPage.module.css'

function subscribe(onChange: () => void) {
  window.addEventListener('hashchange', onChange)
  return () => window.removeEventListener('hashchange', onChange)
}

/** An invite (`/invite#…`) or a link to choose a new password (`/reset-password#…`). */
export function LinkPage({ session }: { session: Session }) {
  const token = useSyncExternalStore(subscribe, () => window.location.hash.slice(1))
  if (session.state === 'signedIn' || session.state === 'pending') {
    return (
      <Card>
        <h1>You're signed in as {session.user.name}</h1>
        <p className={styles.lead}>Sign out to use this link.</p>
        <button type="button" className={styles.submit} onClick={signOut}>
          Sign out
        </button>
        <button
          type="button"
          className={styles.quiet}
          onClick={() => navigate('/', { replace: true })}
        >
          Stay signed in
        </button>
      </Card>
    )
  }
  return <UseLink key={token} token={token} session={session} />
}

/** What a provider's round trip left in the URL, removed so a reload doesn't repeat it. */
function takeError() {
  const error = new URLSearchParams(window.location.search).get('sign_in_error')
  if (error) {
    window.history.replaceState(null, '', window.location.pathname + window.location.hash)
  }
  return error
}

function UseLink({ token, session }: { token: string; session: Session }) {
  const [info, setInfo] = useState<LinkInfo | null>(null)
  const [broken, setBroken] = useState<string | null>(null)
  const [name, setName] = useState('')
  const [password, setPassword] = useState('')
  const [again, setAgain] = useState('')
  const [error, setError] = useState(takeError)
  const [busy, setBusy] = useState(false)
  const [signOutDevices, setSignOutDevices] = useState(true)
  const options = session.state === 'signedOut' ? session.options : null
  const [wantsPassword, setWantsPassword] = useState(false)

  useEffect(() => {
    api.link(token).then(
      (link) => {
        setInfo(link)
        setName(link.name)
      },
      (e: Error) => setBroken(e.message),
    )
  }, [token])

  if (broken) {
    return (
      <Card>
        <h1>This link doesn't work</h1>
        <p className={styles.lead}>{broken}</p>
        <button
          type="button"
          className={styles.quiet}
          onClick={() => navigate('/', { replace: true })}
        >
          Go to sign in
        </button>
      </Card>
    )
  }
  if (!info) {
    return (
      <Card>
        <p className={styles.lead}>Checking…</p>
      </Card>
    )
  }

  const invite = info.kind === 'invite'
  const providers = invite ? (options?.providers ?? []) : []
  const showPassword = !providers.length || (options?.passwordSignIn ?? true) || wantsPassword

  const attempt = async (act: () => Promise<void>) => {
    setBusy(true)
    setError(null)
    try {
      await act()
    } catch (e) {
      setError((e as Error).message)
      setBusy(false)
    }
  }

  const submit = (e: FormEvent) => {
    e.preventDefault()
    if (password !== again) {
      setError("The passwords don't match.")
      return
    }
    attempt(async () => {
      const user = await api.acceptLink(
        token,
        password,
        invite ? { name } : { sign_out_devices: signOutDevices },
      )
      signedIn(user)
      navigate('/', { replace: true })
    })
  }

  const continueWith = (key: string) =>
    attempt(async () => {
      const { url } = await api.startInvite(key, token, name)
      holdInvite(token)
      window.location.assign(url)
    })

  return (
    <Card onSubmit={submit}>
      <h1>{invite ? `You're invited to ${info.server_name}` : 'Choose a new password'}</h1>
      {info.message && <p className={styles.message}>{info.message}</p>}
      {!invite && (
        <p className={styles.lead}>
          For {info.name} on {info.server_name}. You'll be signed out in other browsers.
        </p>
      )}
      {error && (
        <p className={styles.error} role="alert">
          {error}
        </p>
      )}
      {invite ? (
        <Field
          label="Username"
          name="username"
          value={name}
          onChange={setName}
          autoComplete="username"
        />
      ) : (
        <AccountName name={info.name} />
      )}
      {providers.length > 0 && (
        <div className={styles.providers}>
          {providers.map((p) => (
            <button
              key={p.key}
              type="button"
              className={styles.provider}
              disabled={busy || !name.trim()}
              onClick={() => continueWith(p.key)}
            >
              Continue with {p.name}
            </button>
          ))}
        </div>
      )}
      {providers.length > 0 && showPassword && <p className={styles.or}>or</p>}
      {!showPassword && (
        <button type="button" className={styles.quiet} onClick={() => setWantsPassword(true)}>
          Use a password
        </button>
      )}
      {showPassword && (
        <>
          <Field
            label="Password (8+ characters)"
            name="password"
            type="password"
            value={password}
            onChange={setPassword}
            autoComplete="new-password"
          />
          <Field
            label="Password again"
            name="password-again"
            type="password"
            value={again}
            onChange={setAgain}
            autoComplete="new-password"
          />
          {!invite && (
            <label className={styles.check}>
              <input
                type="checkbox"
                checked={signOutDevices}
                onChange={(e) => setSignOutDevices(e.target.checked)}
              />
              Also sign out TVs and apps
            </label>
          )}
          <button type="submit" className={styles.submit} disabled={busy}>
            {invite ? 'Create account' : 'Save and sign in'}
          </button>
        </>
      )}
    </Card>
  )
}
