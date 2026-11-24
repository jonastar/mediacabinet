import { signOut, useUser } from '../lib/session'
import { SignOutIcon } from './Icons'
import { Link } from './Link'
import styles from './Shell.module.css'

/** Who you are, linking to your account, and signing out. At the foot of a sidebar. */
export function UserMenu({ path }: { path: string }) {
  const user = useUser()
  return (
    <div className={styles.user}>
      <Link
        to="/account"
        className={styles.who}
        title="Account"
        aria-current={path === '/account' ? 'page' : undefined}
      >
        <span className={styles.avatar} aria-hidden="true">
          {(user.is_guest ? 'Guest' : user.name).slice(0, 1).toUpperCase()}
        </span>
        <span className={styles.identity}>
          <span className={styles.name}>{user.is_guest ? 'Guest' : user.name}</span>
          <span className={styles.role}>
            {user.is_admin ? 'Admin' : user.is_guest ? 'Trying it out' : 'Account'}
          </span>
        </span>
      </Link>
      <button
        type="button"
        className={styles.signOut}
        title="Sign out"
        aria-label="Sign out"
        onClick={() => {
          if (
            !user.is_guest ||
            window.confirm('Sign out? As a guest, what you watched and saved is forgotten.')
          ) {
            signOut()
          }
        }}
      >
        <SignOutIcon />
      </button>
    </div>
  )
}
