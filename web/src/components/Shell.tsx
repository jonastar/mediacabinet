import type { ReactNode } from 'react'
import { api, type Library, type LibraryKind } from '../api/client'
import { useApi } from '../api/useApi'
import { useLiveEvents } from '../lib/live'
import { usePath } from '../lib/router'
import { Brand } from './Brand'
import { Link } from './Link'
import { useUser } from '../lib/session'
import { ManageSidebar } from '../pages/manage/ManageSidebar'
import { UserMenu } from './UserMenu'
import {
  ActivityIcon,
  CalendarIcon,
  FolderIcon,
  HomeIcon,
  MoviesIcon,
  RemoteIcon,
  SettingsIcon,
  TvIcon,
} from './Icons'
import styles from './Shell.module.css'

interface NavItem {
  to: string
  label: string
  icon: ReactNode
}

const WATCH_NAV: NavItem[] = [
  { to: '/', label: 'Home', icon: <HomeIcon /> },
  { to: '/calendar', label: 'Calendar', icon: <CalendarIcon /> },
  { to: '/activity', label: 'Activity', icon: <ActivityIcon /> },
]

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
      <main className={styles.main}>{children}</main>
    </div>
  )
}

function MainSidebar({ path, isAdmin }: { path: string; isAdmin: boolean }) {
  const libraries = useApi('libraries', api.libraries)
  useLiveEvents(['library.added', 'library.removed'], libraries.reload)

  return (
    <nav aria-label="Main" className={styles.sidebar}>
      <Link to="/" className={styles.brand}>
        <Brand />
      </Link>
      {WATCH_NAV.map((item) => (
        <NavLink key={item.to} item={item} path={path} />
      ))}
      {/* The TV app, served beside this one: a page load, not a route here. */}
      <a
        href="/tv-mode/"
        className={styles.link}
        title="Browse and watch with a remote or arrow keys"
      >
        <RemoteIcon />
        TV mode
      </a>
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
