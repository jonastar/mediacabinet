import { useEffect, useState } from 'react'
import { api } from '../api/client'
import { useApi } from '../api/useApi'
import { useLiveEvents } from '../lib/live'
import { navigate } from '../lib/router'
import { useUser } from '../lib/session'
import { ActivityStatus } from './ActivityStatus'
import { Brand } from './Brand'
import { CastIcon, SearchIcon, SettingsIcon } from './Icons'
import { Link } from './Link'
import { UserMenu } from './UserMenu'
import styles from './TopBar.module.css'

/**
 * Across the top of every page but the player: the logo, search, what's happening,
 * casting, Manage for admins, and who you are.
 */
export function TopBar({ path }: { path: string }) {
  const user = useUser()
  const server = useApi('server-info', api.serverInfo)
  useLiveEvents(['server.changed'], server.reload)
  const name = server.data?.name
  useEffect(() => {
    if (name) {
      document.title = name
    }
  }, [name])
  const managing = path === '/manage' || path.startsWith('/manage/')

  return (
    <header className={styles.bar}>
      <Link to="/" className={styles.brand}>
        <Brand />
      </Link>
      <Search />
      <Link to="/search" className={`${styles.button} ${styles.searchButton}`} aria-label="Search">
        <SearchIcon />
      </Link>
      <div className={styles.actions}>
        <ActivityStatus path={path} />
        <button
          type="button"
          className={styles.button}
          aria-label="Cast"
          title="Casting isn't ready yet"
          disabled
        >
          <CastIcon />
        </button>
        {user.is_admin && (
          <Link
            to="/manage"
            className={styles.button}
            aria-label="Manage"
            title="Manage"
            aria-current={managing ? 'page' : undefined}
          >
            <SettingsIcon />
          </Link>
        )}
        <span className={styles.divider} aria-hidden="true" />
        <UserMenu path={path} />
      </div>
    </header>
  )
}

function Search() {
  const [query, setQuery] = useState('')
  return (
    <form
      role="search"
      className={styles.search}
      onSubmit={(e) => {
        e.preventDefault()
        if (query.trim()) {
          navigate(`/search?q=${encodeURIComponent(query.trim())}`)
        }
      }}
    >
      <SearchIcon />
      <input
        type="search"
        aria-label="Search"
        placeholder="Search shows, movies and episodes"
        value={query}
        onChange={(e) => setQuery(e.target.value)}
      />
    </form>
  )
}
