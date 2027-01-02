import { useEffect, useState, type FormEvent, type ReactNode } from 'react'
import { api, type Confirmation } from '../api/client'
import { AccountName } from '../components/AccountName'
import { Brand } from '../components/Brand'
import {
  checkSession,
  signedIn,
  signedOutOnPurpose,
  signOut,
  type SignInOptions,
} from '../lib/session'
import styles from './AuthPage.module.css'

export function Field({
  label,
  name,
  type = 'text',
  value,
  onChange,
  autoComplete,
}: {
  label: string
  /** Also the id; password managers go by both. */
  name: string
  type?: string
  value: string
  onChange: (value: string) => void
  autoComplete: string
}) {
  return (
    <label className={styles.field}>
      {label}
      <input
        id={name}
        name={name}
        type={type}
        value={value}
        autoComplete={autoComplete}
        autoCapitalize="none"
        spellCheck={false}
        required
        onChange={(e) => onChange(e.target.value)}
      />
    </label>
  )
}

export function Card({
  children,
  onSubmit,
}: {
  children: ReactNode
  onSubmit?: (e: FormEvent) => void
}) {
  return (
    <main className={styles.page}>
      <form className={styles.card} onSubmit={onSubmit ?? ((e) => e.preventDefault())}>
        <span className={styles.brand}>
          <Brand />
        </span>
        {children}
      </form>
    </main>
  )
}

/**
 * What a provider's round trip left in the URL: an error, or `confirm` for
 * "Is this you?". Also `guest`, for a link that goes straight in as a guest
 * (a demo server's "Try it"). Read once, then removed so a reload doesn't
 * repeat it.
 */
function takeSignInParams() {
  const params = new URLSearchParams(window.location.search)
  const error = params.get('sign_in_error')
  const confirm = params.get('sign_in') === 'confirm'
  const guest = params.has('guest')
  if (error || params.has('sign_in') || guest) {
    params.delete('sign_in_error')
    params.delete('sign_in')
    params.delete('guest')
    const rest = params.toString()
    window.history.replaceState(null, '', window.location.pathname + (rest ? `?${rest}` : ''))
  }
  return { error, confirm, guest }
}

/** Sign in, or on a fresh install, create the admin account. */
export function AuthPage({ setup, options }: { setup: boolean; options?: SignInOptions }) {
  const [params] = useState(takeSignInParams)
  const [confirming, setConfirming] = useState(params.confirm)
  const [name, setName] = useState('')
  const [password, setPassword] = useState('')
  const [again, setAgain] = useState('')
  const [error, setError] = useState<string | null>(params.error)
  const [busy, setBusy] = useState(false)
  const providers = setup ? [] : (options?.providers ?? [])
  const guestAccess = !setup && (options?.guestAccess ?? false)
  const [asGuest, setAsGuest] = useState(guestAccess && params.guest && !params.error)
  const passwordFirst = setup || !providers.length || (options?.passwordSignIn ?? true)
  const [showPassword, setShowPassword] = useState(passwordFirst)
  // Password sign-in hidden and one provider: go straight there, unless
  // something went wrong or they just signed out.
  const straightTo =
    !passwordFirst &&
    !guestAccess &&
    providers.length === 1 &&
    !params.error &&
    !confirming &&
    !signedOutOnPurpose()
      ? providers[0]
      : null

  useEffect(() => {
    if (straightTo) {
      window.location.assign(api.signInWithUrl(straightTo.key))
    }
  }, [straightTo])

  useEffect(() => {
    if (!asGuest) {
      return
    }
    api.guest().then(signedIn, (err: Error) => {
      setError(err.message)
      setAsGuest(false)
    })
  }, [asGuest])

  if (confirming) {
    return <Confirm onCancel={() => setConfirming(false)} />
  }
  if (straightTo) {
    return (
      <Card>
        <p className={styles.lead}>Taking you to {straightTo.name}…</p>
      </Card>
    )
  }
  if (asGuest) {
    return (
      <Card>
        <p className={styles.lead}>Letting you in as a guest…</p>
      </Card>
    )
  }

  const submit = async (e: FormEvent) => {
    e.preventDefault()
    if (setup && password !== again) {
      setError("The passwords don't match.")
      return
    }
    setBusy(true)
    setError(null)
    try {
      signedIn(setup ? await api.setup(name, password) : await api.login(name, password))
    } catch (err) {
      setError((err as Error).message)
    } finally {
      setBusy(false)
    }
  }

  return (
    <Card onSubmit={submit}>
      <h1>{setup ? 'Create your account' : 'Sign in'}</h1>
      {setup && (
        <p className={styles.lead}>
          You'll be the admin. You can add accounts for everyone else afterwards.
        </p>
      )}
      {providers.length > 0 && (
        <div className={styles.providers}>
          {providers.map((p) => (
            <a key={p.key} className={styles.provider} href={api.signInWithUrl(p.key)}>
              Sign in with {p.name}
            </a>
          ))}
        </div>
      )}
      {error && (
        <p className={styles.error} role="alert">
          {error}
        </p>
      )}
      {providers.length > 0 && showPassword && <p className={styles.or}>or</p>}
      {!showPassword && (
        <button type="button" className={styles.quiet} onClick={() => setShowPassword(true)}>
          Use a password
        </button>
      )}
      {showPassword && (
        <>
          <Field
            label="Username"
            name="username"
            value={name}
            onChange={setName}
            autoComplete="username"
          />
          <Field
            label="Password"
            name="password"
            type="password"
            value={password}
            onChange={setPassword}
            autoComplete={setup ? 'new-password' : 'current-password'}
          />
          {setup && (
            <Field
              label="Password again"
              name="password-again"
              type="password"
              value={again}
              onChange={setAgain}
              autoComplete="new-password"
            />
          )}
          <button type="submit" className={styles.submit} disabled={busy}>
            {setup ? 'Create account' : 'Sign in'}
          </button>
        </>
      )}
      {guestAccess && (
        <>
          <p className={styles.or}>or</p>
          <button type="button" className={styles.guest} onClick={() => setAsGuest(true)}>
            Continue as guest
          </button>
          <p className={styles.note}>What you watch is forgotten when you sign out.</p>
        </>
      )}
    </Card>
  )
}

/** "Is this you?": the provider's verified email belongs to an account here. */
function Confirm({ onCancel }: { onCancel: () => void }) {
  const [info, setInfo] = useState<Confirmation | null>(null)
  const [password, setPassword] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  useEffect(() => {
    api.confirmation().then(setInfo, (e: Error) => setError(e.message))
  }, [])

  const act = async (call: () => ReturnType<typeof api.confirm>) => {
    setBusy(true)
    setError(null)
    try {
      signedIn(await call())
    } catch (err) {
      setError((err as Error).message)
    } finally {
      setBusy(false)
    }
  }

  if (!info) {
    return (
      <Card>
        <h1>Is this you?</h1>
        {error ? (
          <>
            <p className={styles.error} role="alert">
              {error}
            </p>
            <button type="button" className={styles.submit} onClick={onCancel}>
              Back to sign in
            </button>
          </>
        ) : (
          <p className={styles.lead}>Checking…</p>
        )}
      </Card>
    )
  }

  return (
    <Card
      onSubmit={(e) => {
        e.preventDefault()
        act(() => api.confirm(password))
      }}
    >
      <h1>Is this you?</h1>
      <p className={styles.lead}>
        The email address of your {info.provider} account belongs to <b>{info.account}</b> here.
        Prove it's you to link the two; after that, {info.provider} signs you straight in.
      </p>
      {info.has_password && (
        <>
          <AccountName name={info.account} />
          <Field
            label={`${info.account}'s password`}
            name="password"
            type="password"
            value={password}
            onChange={setPassword}
            autoComplete="current-password"
          />
          <button type="submit" className={styles.submit} disabled={busy || !password}>
            Link and sign in
          </button>
        </>
      )}
      {info.other_providers.length > 0 && (
        <div className={styles.providers}>
          {info.other_providers.map((p) => (
            <a
              key={p.key}
              className={styles.provider}
              href={api.signInWithUrl(p.key, { thenConfirm: true })}
            >
              Prove it with {p.name}
            </a>
          ))}
        </div>
      )}
      {error && (
        <p className={styles.error} role="alert">
          {error}
        </p>
      )}
      <button
        type="button"
        className={styles.quiet}
        disabled={busy}
        onClick={() => act(api.declineConfirm)}
      >
        No, make me a new account
      </button>
    </Card>
  )
}

/** Signed in with another account, waiting for an admin to let them in. */
export function PendingPage({ name }: { name: string }) {
  useEffect(() => {
    // Let them in as soon as they come back to the tab after being approved.
    const recheck = () => {
      if (document.visibilityState === 'visible') {
        checkSession()
      }
    }
    const timer = window.setInterval(recheck, 30_000)
    window.addEventListener('focus', recheck)
    return () => {
      window.clearInterval(timer)
      window.removeEventListener('focus', recheck)
    }
  }, [])
  return (
    <Card>
      <h1>Almost there, {name}</h1>
      <p className={styles.lead}>
        An admin needs to let you in. This page carries on by itself once they have.
      </p>
      <button type="button" className={styles.quiet} onClick={signOut}>
        Sign out
      </button>
    </Card>
  )
}
