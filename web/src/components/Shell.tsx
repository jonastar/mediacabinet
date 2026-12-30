import { useLibraryList, useServerInfo } from '../api/shared'
import { type ReactNode } from 'react'
import { type Library, type LibraryKind } from '../api/client'
import { type Connection, useLiveConnection } from '../lib/live'
import { usePath } from '../lib/router'
import { Link } from './Link'
import { MotdBanner } from './MotdBanner'
import { useUser } from '../lib/session'
import { ManageSidebar } from '../pages/manage/ManageSidebar'
import { TopBar } from './TopBar'
import { CalendarIcon, FolderIcon, HomeIcon, MoviesIcon, RequestsIcon, TvIcon } from './Icons'
import styles from './Shell.module.css'

interface NavItem {
  to: string
  label: string
  icon: ReactNode
}

const HOME: NavItem = { to: '/', label: 'Home', icon: <HomeIcon /> }
const REQUESTS: NavItem = { to: '/requests', label: 'Requests', icon: <RequestsIcon /> }
const CALENDAR: NavItem = { to: '/calendar', label: 'Calendar', icon: <CalendarIcon /> }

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

/** The top bar, then the sidebar and the page. Manage has a sidebar of its own. */
export function Shell({ children }: { children: ReactNode }) {
  const path = usePath()
  const user = useUser()
  const managing = user.role === 'admin' && isCurrent('/manage', path)
  return (
    <div className={styles.shell}>
      <TopBar path={path} />
      <div className={styles.body}>
        {managing ? <ManageSidebar path={path.replace(/\/+$/, '')} /> : <MainSidebar path={path} />}
        <main className={styles.main}>
          <MotdBanner />
          {children}
        </main>
      </div>
    </div>
  )
}

const CONNECTION: Record<Connection, string> = {
  connecting: 'Connecting',
  open: 'Connected',
  lost: 'Connection lost, trying again',
}

/** Which server this is, with a dot for whether the live connection to it is up. */
function ServerName({ name }: { name: string }) {
  const connection = useLiveConnection()
  return (
    <div className={styles.server} title={`${name} · ${CONNECTION[connection]}`}>
      <span className={`${styles.dot} ${styles[connection] ?? ''}`} aria-hidden="true" />
      <span className={styles.serverName}>{name}</span>
      <span className="visually-hidden">{CONNECTION[connection]}</span>
    </div>
  )
}

function MainSidebar({ path }: { path: string }) {
  const libraries = useLibraryList()
  const { role } = useUser()
  const server = useServerInfo()
  const name = server.data?.name
  const showCalendar = server.data?.show_calendar

  return (
    <nav aria-label="Main" className={styles.sidebar}>
      {/* The default name would only repeat the wordmark above. */}
      {name && name !== 'Media Cabinet' && <ServerName name={name} />}
      <NavLink item={HOME} path={path} />
      {showCalendar && <NavLink item={CALENDAR} path={path} />}
      {libraries.data && libraries.data.length > 0 && (
        <>
          <div className={styles.divider} />
          <span className={styles.section}>Libraries</span>
          {libraries.data.map((library) => (
            <NavLink key={library.id} item={libraryItem(library)} path={path} />
          ))}
        </>
      )}
      {role !== 'guest' && (
        <>
          <div className={styles.divider} />
          <NavLink item={REQUESTS} path={path} />
        </>
      )}
    </nav>
  )
}
