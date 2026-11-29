import { type ReactNode, useEffect } from 'react'
import { api, type Library, type LibraryKind } from '../api/client'
import { useApi } from '../api/useApi'
import { useLiveEvents } from '../lib/live'
import { usePath } from '../lib/router'
import { Brand } from './Brand'
import { Link } from './Link'
import { MotdBanner } from './MotdBanner'
import { useUser } from '../lib/session'
import { ManageSidebar } from '../pages/manage/ManageSidebar'
import { UserMenu } from './UserMenu'
import { useNowPlaying } from '../pages/activity/useNowPlaying'
import {
  ActivityIcon,
  CalendarIcon,
  FolderIcon,
  HomeIcon,
  MoviesIcon,
  SettingsIcon,
  TvIcon,
} from './Icons'
import styles from './Shell.module.css'

interface NavItem {
  to: string
  label: string
  icon: ReactNode
  /** A badge, such as how many things are playing. */
  count?: number
  countTitle?: string
}

const WATCH_NAV: NavItem[] = [
  { to: '/', label: 'Home', icon: <HomeIcon /> },
  { to: '/calendar', label: 'Calendar', icon: <CalendarIcon /> },
  { to: '/activity', label: 'Activity', icon: <ActivityIcon /> },
]

/** How often the sidebar checks what's playing, for the badge on Activity. */
const NOW_PLAYING_EVERY_MS = 15_000

const MANAGE: NavItem = { to: '/manage', label: 'Manage', icon: <SettingsIcon /> }

const LIBRARY_ICONS: Record<LibraryKind, ReactNode> = {
  tv: <TvIcon />,
  movies: <MoviesIcon />,
  folders: <FolderIcon />,
}

function libraryItem(library: Library): NavItem {
  return {
    to: `/library/${library.id}`,
    label: library.name,
    icon: LIBRARY_ICONS[library.kind as LibraryKind],
  }
}

function isCurrent(to: string, path: string) {
  return to === '/' ? path === '/' : path === to || path.startsWith(`${to}/`)
}

function NavLink({ item, path }: { item: NavItem; path: string }) {
  return (
    <Link
      to={item.to}
      className={styles.link}
      aria-current={isCurrent(item.to, path) ? 'page' : undefined}
    >
      {item.icon}
      {item.label}
      {item.count ? (
        <span className={styles.badge} title={item.countTitle}>
          {item.count}
        </span>
      ) : null}
    </Link>
  )
}

/** The sidebar and the page. Manage has a sidebar of its own. */
export function Shell({ children }: { children: ReactNode }) {
  const path = usePath()
  const user = useUser()
  const managing = user.is_admin && isCurrent(MANAGE.to, path)
  return (
    <div className={styles.shell}>
      {managing ? (
        <ManageSidebar path={path.replace(/\/+$/, '')} />
      ) : (
        <MainSidebar path={path} isAdmin={user.is_admin} />
      )}
      <main className={styles.main}>
        <MotdBanner />
        {children}
      </main>
    </div>
  )
}

function MainSidebar({ path, isAdmin }: { path: string; isAdmin: boolean }) {
  const libraries = useApi('libraries', api.libraries)
  useLiveEvents(['library.added', 'library.removed'], libraries.reload)
  const server = useApi('server-info', api.serverInfo)
  useLiveEvents(['server.changed'], server.reload)
  const playing = useNowPlaying(NOW_PLAYING_EVERY_MS)
  const streams = playing.data?.streams.length ?? 0
  const nav = WATCH_NAV.map((item) =>
    item.to === '/activity'
      ? { ...item, count: streams, countTitle: `${streams} playing now` }
      : item,
  )
  const name = server.data?.name
  useEffect(() => {
    if (name) {
      document.title = name
    }
  }, [name])

  return (
    <nav aria-label="Main" className={styles.sidebar}>
      <div className={styles.brandBlock}>
        <Link to="/" className={styles.brand}>
          <Brand />
        </Link>
        {/* The default name would only repeat the wordmark. */}
        {name && name !== 'Media Cabinet' && <span className={styles.serverName}>{name}</span>}
      </div>
      {nav.map((item) => (
        <NavLink key={item.to} item={item} path={path} />
      ))}
      {libraries.data && libraries.data.length > 0 && (
        <>
          <div className={styles.divider} />
          <span className={styles.section}>Libraries</span>
          {libraries.data.map((library) => (
            <NavLink key={library.id} item={libraryItem(library)} path={path} />
          ))}
        </>
      )}
      <div className={styles.bottom}>{isAdmin && <NavLink item={MANAGE} path={path} />}</div>
      <UserMenu path={path} />
    </nav>
  )
}
