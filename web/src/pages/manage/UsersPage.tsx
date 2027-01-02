import { useEffect, useState } from 'react'
import {
  api,
  type ManagedUser,
  type NewLink,
  type ProviderView,
  type SignInSettings,
  type TestReport,
} from '../../api/client'
import { type ApiState, useApi } from '../../api/useApi'
import { Failed, Loading } from '../../components/Status'
import { ago } from '../../lib/format'
import { useUser } from '../../lib/session'
import settings from '../Settings.module.css'
import { InvitePanel, LinkPanel, OpenInvites } from './Invites'
import { ProviderForm } from './ProviderForm'
import { TestReportView } from './ProviderTest'
import { announce, USERS_CHANGED_EVENT } from './events'
import { PRESETS, presetOf } from './providerPresets'
import { ActionMenu, ManageFrame, type MenuAction, SectionCard, SidePanel } from './ui'
import ui from './ui.module.css'
import styles from './Users.module.css'

/** Runs a change, then `done`; keeps the error to show. */
function useAction(done: () => void) {
  const [error, setError] = useState<string | null>(null)
  const act = async (change: () => Promise<unknown>) => {
    setError(null)
    try {
      await change()
      done()
      announce(USERS_CHANGED_EVENT)
    } catch (e) {
      setError((e as Error).message)
    }
  }
  return { error, act }
}

function signInMethods(user: ManagedUser) {
  const methods = user.logins.map((l) => l.provider_name)
  if (user.has_password) {
    methods.unshift('Password')
  }
  return methods.length ? methods.join(', ') : 'No way to sign in'
}

function Waiting({ user, onChange }: { user: ManagedUser; onChange: () => void }) {
  const { error, act } = useAction(onChange)
  const via = user.logins[0]
  return (
    <li className={settings.item}>
      <span className={settings.itemText}>
        <b>{user.name}</b>
        <span className={settings.muted}>
          {[
            user.email ?? via?.email,
            via && `signed in with ${via.provider_name}`,
            ago(user.created_at),
          ]
            .filter(Boolean)
            .join(' · ')}
        </span>
        {error && <span className={settings.warning}>{error}</span>}
      </span>
      <span className={settings.row}>
        <button
          type="button"
          className={`${settings.button} ${settings.primary}`}
          onClick={() => act(() => api.setUserStatus(user.id, 'active'))}
        >
          Let in
        </button>
        <button
          type="button"
          className={`${settings.button} ${settings.danger}`}
          title="They'll be told their access was declined if they sign in again"
          onClick={() => act(() => api.setUserStatus(user.id, 'disabled'))}
        >
          Decline
        </button>
      </span>
    </li>
  )
}

function UserRow({ user, onChange }: { user: ManagedUser; onChange: () => void }) {
  const me = useUser()
  const { error, act } = useAction(onChange)
  const [link, setLink] = useState<NewLink | null>(null)
  const off = user.status === 'disabled'
  const setPassword = () => {
    const password = window.prompt(
      user.has_password
        ? `New password for ${user.name} (at least 8 characters). They'll be signed out everywhere.`
        : `A password for ${user.name} (at least 8 characters), as well as how they sign in now.`,
    )
    if (password) {
      act(() => api.updateUser(user.id, { password }))
    }
  }
  const setEmail = () => {
    const email = window.prompt(
      `Email address for ${user.name}. Signing in with another account that has this address (verified) offers to link the two. Leave empty to remove it.`,
      user.email ?? '',
    )
    if (email !== null) {
      act(() => api.updateUser(user.id, { email }))
    }
  }
  const role = user.role === 'admin' ? 'Admin' : 'Viewer'
  const self = user.id === me.id
  const actions: MenuAction[] = [
    { label: 'Email…', onClick: setEmail },
    { label: user.has_password ? 'Reset password…' : 'Set password…', onClick: setPassword },
    {
      label: 'Password link…',
      disabled: off,
      title: off
        ? 'Turn them on first'
        : 'A link for them to choose a new password themselves. Works once, for a day.',
      onClick: () => act(async () => setLink(await api.createPasswordLink(user.id))),
    },
    {
      label: user.role === 'admin' ? 'Make viewer' : 'Make admin',
      disabled: !!user.role_from,
      title: user.role_from
        ? `Managed by ${user.role_from}: its admin group decides this`
        : undefined,
      onClick: () =>
        act(() => api.updateUser(user.id, { role: user.role === 'admin' ? 'user' : 'admin' })),
    },
    // TODO: overrides of the request rules, once they're built.
    { label: 'Request rules…', disabled: true, title: 'Request rules aren’t built yet' },
  ]
  for (const l of user.logins) {
    actions.push({
      label: `Unlink ${l.provider_name}…`,
      title: l.email ?? undefined,
      onClick: () => {
        if (window.confirm(`Unlink ${user.name}'s ${l.provider_name} account?`)) {
          act(() => api.unlinkUser(user.id, l.id))
        }
      },
    })
  }
  if (!self && user.role !== 'admin') {
    actions.push({
      label: off ? 'Turn on' : 'Turn off',
      title: off ? undefined : 'Signs them out; they keep their watch history',
      onClick: () => act(() => api.setUserStatus(user.id, off ? 'active' : 'disabled')),
    })
  }
  if (!self) {
    actions.push({
      label: 'Remove…',
      danger: true,
      onClick: () => {
        if (window.confirm(`Remove ${user.name} and their watch history?`)) {
          act(() => api.deleteUser(user.id))
        }
      },
    })
  }
  return (
    <tr>
      <td>
        <span className={styles.person}>
          <span className={styles.avatar} aria-hidden="true">
            {user.name.slice(0, 1).toUpperCase()}
          </span>
          <span className={settings.itemText}>
            <b>
              {user.name}
              {self && ' (you)'}
              {off && <span className={styles.badge}>Turned off</span>}
            </b>
            <span className={ui.muted}>
              {user.email && `${user.email} · `}added {ago(user.created_at)}
            </span>
            {error && <span className={ui.error}>{error}</span>}
          </span>
        </span>
      </td>
      <td>{user.role_from ? `${role} (from ${user.role_from})` : role}</td>
      <td>{signInMethods(user)}</td>
      <td>
        <ActionMenu small label="⋯" name={`Actions for ${user.name}`} actions={actions} />
        {link && (
          <LinkPanel
            title={`New password for ${user.name}`}
            link={link}
            onDone={() => setLink(null)}
          />
        )}
      </td>
    </tr>
  )
}

function AddUser({ onDone, onClose }: { onDone: () => void; onClose: () => void }) {
  const [draft, setDraft] = useState({ name: '', password: '', admin: false })
  const [error, setError] = useState<string | null>(null)
  const create = async () => {
    setError(null)
    try {
      await api.createUser(draft.name, draft.password, draft.admin ? 'admin' : 'user')
      onDone()
    } catch (e) {
      setError((e as Error).message)
    }
  }
  return (
    <SidePanel title="Add user" onClose={onClose}>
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
            value={draft.name}
            onChange={(e) => setDraft({ ...draft, name: e.target.value })}
          />
        </label>
        <label className={ui.field}>
          Password (8+ characters)
          <input
            className={ui.input}
            type="password"
            autoComplete="new-password"
            value={draft.password}
            onChange={(e) => setDraft({ ...draft, password: e.target.value })}
          />
        </label>
        <label className={ui.check}>
          <input
            type="checkbox"
            checked={draft.admin}
            onChange={(e) => setDraft({ ...draft, admin: e.target.checked })}
          />
          <span>
            Admin
            <span className={ui.muted}>Can also manage libraries, matching and settings.</span>
          </span>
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
          <button
            type="submit"
            className={`${ui.button} ${ui.primary}`}
            disabled={!draft.name.trim() || !draft.password}
          >
            Add user
          </button>
        </div>
      </form>
    </SidePanel>
  )
}

function Users({ users }: { users: ApiState<ManagedUser[]> }) {
  const [adding, setAdding] = useState(false)
  const [inviting, setInviting] = useState(false)
  const invites = useApi('invites', api.invites)
  if (users.error) {
    return <Failed error={users.error} onRetry={users.reload} />
  }
  const waiting = users.data?.filter((u) => u.status === 'pending') ?? []
  const others = users.data?.filter((u) => u.status !== 'pending') ?? []
  return (
    <SectionCard
      id="users"
      title="Users"
      aside={
        <>
          <button type="button" className={ui.button} onClick={() => setAdding(true)}>
            Add user
          </button>
          <button
            type="button"
            className={`${ui.button} ${ui.primary}`}
            onClick={() => setInviting(true)}
          >
            Invite
          </button>
        </>
      }
    >
      {waiting.length > 0 && (
        <section aria-labelledby="waiting" className={ui.section}>
          <h2 id="waiting">Waiting to be let in</h2>
          <p className={ui.muted}>
            They signed in with another account. Once let in, they can watch everything; you can
            make them an admin afterwards.
          </p>
          <ul className={settings.list}>
            {waiting.map((u) => (
              <Waiting key={u.id} user={u} onChange={users.reload} />
            ))}
          </ul>
        </section>
      )}
      <OpenInvites invites={invites} />
      {!users.data && <Loading />}
      {users.data && (
        <div className={ui.tableWrap}>
          <table className={ui.table}>
            <thead>
              <tr>
                <th scope="col">Username</th>
                <th scope="col">Role</th>
                <th scope="col">Signs in with</th>
                <th scope="col">
                  <span className="visually-hidden">Actions</span>
                </th>
              </tr>
            </thead>
            <tbody>
              {others.map((u) => (
                <UserRow key={u.id} user={u} onChange={users.reload} />
              ))}
            </tbody>
          </table>
        </div>
      )}
      {inviting && <InvitePanel onMade={invites.reload} onClose={() => setInviting(false)} />}
      {adding && (
        <AddUser
          onClose={() => setAdding(false)}
          onDone={() => {
            setAdding(false)
            users.reload()
            announce(USERS_CHANGED_EVENT)
          }}
        />
      )}
    </SectionCard>
  )
}

function providerState(p: ProviderView) {
  const parts = []
  if (!p.enabled) {
    parts.push('Off')
  }
  if (p.env?.missing) {
    parts.push('its variables are no longer set')
  } else if (p.env?.overridden) {
    parts.push(`edited here instead of ${p.env.prefix}*`)
  } else if (p.env) {
    parts.push(`from ${p.env.prefix}*`)
  }
  parts.push(p.users === 1 ? '1 person linked' : `${p.users} people linked`)
  parts.push(p.new_users === 'active' ? 'new people let in' : 'new people wait for approval')
  return parts.join(' · ')
}

function ProviderRow({
  provider,
  base,
  onChange,
}: {
  provider: ProviderView
  base: string
  onChange: () => void
}) {
  const [open, setOpen] = useState(false)
  const { error, act } = useAction(onChange)
  const p = provider
  const fromEnv = !!p.env && !p.env.overridden
  const remove = () => {
    const stranded =
      p.sole_users > 0
        ? ` ${p.sole_users} ${p.sole_users === 1 ? 'person signs' : 'people sign'} in only with it and will be turned off until you give them a password.`
        : ''
    if (
      window.confirm(
        `Remove ${p.name}? Everyone's linked ${p.name} accounts are unlinked.${stranded}`,
      )
    ) {
      act(() => api.deleteProvider(p.key))
    }
  }
  return (
    <li className={settings.item}>
      <span className={settings.itemText}>
        <b>{p.name}</b>
        <span className={settings.muted}>
          {p.kind === 'oidc' && <code>{p.issuer}</code>}
          {p.kind === 'oauth2' && <code>{p.authorize_url}</code>}
          {(p.kind === 'github' || p.kind === 'discord') && presetOf(p.kind, p.preset).label}
        </span>
        <span className={settings.muted}>{providerState(p)}</span>
        {error && <span className={settings.warning}>{error}</span>}
      </span>
      <span className={settings.row}>
        <button type="button" className={settings.button} onClick={() => setOpen(true)}>
          {fromEnv ? 'View' : 'Edit'}
        </button>
        {fromEnv && (
          <button
            type="button"
            className={settings.button}
            title={`Copies the settings here; ${p.env?.prefix}* are ignored from then on`}
            onClick={() => act(() => api.overrideProvider(p.key))}
          >
            Edit here instead
          </button>
        )}
        {p.env?.overridden && !p.env.missing && (
          <button
            type="button"
            className={settings.button}
            title={`Discards changes made here and uses ${p.env.prefix}* again`}
            onClick={() => act(() => api.revertProvider(p.key))}
          >
            Go back to the environment
          </button>
        )}
        {(!fromEnv || p.env?.missing) && (
          <button
            type="button"
            className={`${settings.button} ${settings.danger}`}
            onClick={remove}
          >
            Remove
          </button>
        )}
      </span>
      {open && (
        <SidePanel title={p.name} onClose={() => setOpen(false)}>
          <ProviderForm
            key={`${p.key}:${fromEnv}`}
            provider={p}
            base={base}
            onDone={() => {
              setOpen(false)
              onChange()
            }}
          />
        </SidePanel>
      )}
    </li>
  )
}

/** A test sign-in whose window couldn't hand its report back lands here with `?sign_in_test=`. */
function useLandedTest() {
  const [report, setReport] = useState<TestReport | null>(null)
  useEffect(() => {
    const token = new URLSearchParams(window.location.search).get('sign_in_test')
    if (!token) {
      return
    }
    window.history.replaceState(null, '', window.location.pathname)
    api.testReport(token).then(setReport, () => {})
  }, [])
  return [report, () => setReport(null)] as const
}

/** Providers to choose from; the two ways to add any other share one button. */
const CHOICES = [
  ...PRESETS.filter((p) => p.group !== 'Other').map((p) => ({ id: p.id, label: p.label })),
  { id: 'other-oidc', label: 'Other OIDC / OAuth2' },
]

function Providers({ data }: { data: ApiState<SignInSettings> }) {
  const [landed, dismiss] = useLandedTest()
  const [adding, setAdding] = useState<string | null>(null)
  if (data.error) {
    return <Failed error={data.error} onRetry={data.reload} />
  }
  const s = data.data
  return (
    <SectionCard
      id="providers"
      title="Sign-in providers"
      description={
        <>
          Providers can also come from <code>CABINET_OIDC_*</code> environment variables.
        </>
      }
    >
      {landed && (
        <div className={styles.field}>
          <span className={styles.label}>Test sign-in with {landed.provider}</span>
          <TestReportView report={landed} />
          <span className={settings.row}>
            <button type="button" className={settings.button} onClick={dismiss}>
              Done
            </button>
          </span>
        </div>
      )}
      {!s && <Loading />}
      {s && s.providers.length > 0 && (
        <ul className={settings.list}>
          {s.providers.map((p) => (
            <ProviderRow key={p.key} provider={p} base={s.callback_base} onChange={data.reload} />
          ))}
        </ul>
      )}
      {s && (
        <div role="group" aria-label="Add a provider" className={styles.choices}>
          {CHOICES.map((c) => (
            <button
              key={c.id}
              type="button"
              className={styles.choice}
              onClick={() => setAdding(c.id)}
            >
              {c.label}
            </button>
          ))}
        </div>
      )}
      {s && adding && (
        <SidePanel title="Add a provider" onClose={() => setAdding(null)}>
          <ProviderForm
            provider={null}
            choice={adding}
            base={s.callback_base}
            onDone={() => {
              setAdding(null)
              data.reload()
            }}
          />
        </SidePanel>
      )}
    </SectionCard>
  )
}

function LoginPage({ data }: { data: ApiState<SignInSettings> }) {
  const { error, act } = useAction(data.reload)
  const s = data.data
  if (!s) {
    return null
  }
  const guests = s.guests === 1 ? '1 guest' : `${s.guests} guests`
  return (
    <SectionCard id="login" title="Login page">
      <label
        className={ui.check}
        title={s.password_sign_in_from_env ? 'Set by CABINET_PASSWORD_SIGN_IN' : undefined}
      >
        <input
          type="checkbox"
          checked={s.password_sign_in}
          disabled={s.password_sign_in_from_env}
          onChange={(e) => act(() => api.setPasswordSignIn(e.target.checked))}
        />
        <span>
          Show password sign-in
          <span className={ui.muted}>
            Off: only providers show, with a small “Use a password” link so nobody is locked out.
            With one provider, the login page goes straight there.
          </span>
        </span>
      </label>
      <label
        className={ui.check}
        title={s.guest_access_from_env ? 'Set by CABINET_GUEST_ACCESS' : undefined}
      >
        <input
          type="checkbox"
          checked={s.guest_access}
          disabled={s.guest_access_from_env}
          onChange={(e) => {
            const on = e.target.checked
            if (
              on ||
              !s.guests ||
              window.confirm(
                `Turn off guests? The ${guests.replace('1 ', '')} here now will be signed out and forgotten.`,
              )
            ) {
              act(() => api.setGuestAccess(on))
            }
          }}
        />
        <span>
          Let people continue as a guest
          <span className={ui.muted}>
            For a demo server: anyone who can reach it can watch without an account, and apps can
            offer it too. Each guest can change only their own watch history and playlists, and is
            forgotten when they sign out.
            {s.guest_access && ` ${guests} now. Link straight in with /?guest.`}
          </span>
        </span>
      </label>
      {error && (
        <p className={ui.error} role="alert">
          {error}
        </p>
      )}
    </SectionCard>
  )
}

/** Who can sign in, and how. */
export function UsersPage() {
  const users = useApi('users', api.users)
  const signIn = useApi('sign-in-settings', api.signInSettings)
  const jumps = [
    { id: 'users', label: 'Users', count: users.data?.length },
    { id: 'providers', label: 'Sign-in providers', count: signIn.data?.providers.length },
    { id: 'login', label: 'Login page' },
  ]
  return (
    <ManageFrame
      title="Users & sign-in"
      subtitle={
        <nav aria-label="On this page" className={ui.chips}>
          {jumps.map((j) => (
            <a key={j.id} href={`#${j.id}`} className={styles.jump}>
              {j.label}
              {j.count != null && ` · ${j.count}`}
            </a>
          ))}
        </nav>
      }
    >
      <Users users={users} />
      <Providers data={signIn} />
      <LoginPage data={signIn} />
    </ManageFrame>
  )
}
