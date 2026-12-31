import { useEffect, useState } from 'react'
import { api } from '../../api/client'
import { useApi } from '../../api/useApi'
import { useLiveEvents } from '../../lib/live'
import { BackIcon, FolderIcon, InboxIcon, ReorderIcon, ServerIcon } from '../../components/Icons'
import { Link } from '../../components/Link'
import { LOCALE } from '../../core/locale'
import { filesOf } from '../libraries/roots'
import { useLibraries } from '../libraries/useLibraries'
import { LIBRARIES_CHANGED_EVENT } from './events'
import { ReorderLibraries } from './ReorderLibraries'
import { useCounts } from './useCounts'
import styles from './ManageSidebar.module.css'

type BadgeTone = 'teal' | 'coral' | 'amber' | 'plain' | 'quiet'

interface Item {
  to: string
  label: string
  count?: number
  /** Words in the badge instead of a count. */
  badge?: string
  tone?: BadgeTone
  countTitle?: string
}

function isCurrent(to: string, path: string) {
  return to === '/manage' ? path === to : path === to || path.startsWith(`${to}/`)
}

function SidebarItem({ item, path }: { item: Item; path: string }) {
  return (
    <Link
      to={item.to}
      className={styles.item}
      aria-current={isCurrent(item.to, path) ? 'page' : undefined}
    >
      <span className={styles.label}>{item.label}</span>
      {item.count || item.badge ? (
        <span className={`${styles.badge} ${styles[item.tone ?? 'plain']}`} title={item.countTitle}>
          {item.badge ?? item.count?.toLocaleString(LOCALE)}
        </span>
      ) : null}
    </Link>
  )
}

/** The sidebar while in Manage, in place of the main one. */
export function ManageSidebar({ path }: { path: string }) {
  const counts = useCounts()
  const libraries = useLibraries()
  const updates = useApi('updates', api.updates)
  useLiveEvents(['update.available'], updates.reload)
  const newest = updates.data?.newer[0]?.version
  // On narrow screens the items fold away, and again after going somewhere.
  const [openAt, setOpenAt] = useState<string | null>(null)
  const open = openAt === path
  const [reordering, setReordering] = useState(false)
  const { reload } = libraries
  useEffect(() => {
    window.addEventListener(LIBRARIES_CHANGED_EVENT, reload)
    return () => window.removeEventListener(LIBRARIES_CHANGED_EVENT, reload)
  }, [reload])

  const a = counts.attention
  const content: Item[] = [
    { to: '/manage/requests', label: 'Requests', count: a?.requests, tone: 'amber' },
    { to: '/manage/flagged', label: 'Flagged', count: a?.flagged, tone: 'amber' },
    { to: '/manage/review', label: 'Review queue', count: counts.review, tone: 'amber' },
    { to: '/manage/wanted', label: 'Wanted' },
    { to: '/manage/incoming', label: 'Incoming', count: a?.in_progress, countTitle: 'In progress' },
    { to: '/manage/gaps', label: 'Gaps', count: a?.gap_series, countTitle: 'Series with gaps' },
  ]
  if (a?.missing_files || path === '/manage/missing') {
    content.push({ to: '/manage/missing', label: 'Files missing', count: a?.missing_files })
  }
  const server: Item[] = [
    {
      to: '/manage/general',
      label: 'General',
      badge: newest ? 'Update' : undefined,
      tone: 'amber',
      countTitle: `${newest} is out`,
    },
    { to: '/manage/tasks', label: 'Tasks & schedules' },
    { to: '/manage/transcoding', label: 'Transcoding' },
    {
      to: '/manage/users',
      label: 'Users & sign-in',
      count: counts.waiting,
      tone: 'amber',
      countTitle: `${counts.waiting} waiting to be let in`,
    },
    { to: '/manage/integrations', label: 'Integrations' },
  ]

  return (
    <nav aria-label="Manage" className={styles.sidebar}>
      <Link to="/" className={styles.back}>
        <BackIcon />
        Back to watching
      </Link>
      <div className={styles.title}>Manage</div>
      <button
        type="button"
        className={styles.toggle}
        aria-expanded={open}
        onClick={() => setOpenAt(open ? null : path)}
      >
        Manage <span aria-hidden="true">{open ? '▴' : '▾'}</span>
      </button>
      <div className={`${styles.items} ${open ? '' : styles.closed}`}>
        <SidebarItem item={{ to: '/manage', label: 'Overview' }} path={path} />
        <span className={styles.group}>
          <InboxIcon />
          Content
        </span>
        {content.map((item) => (
          <SidebarItem key={item.to} item={item} path={path} />
        ))}
        <span className={styles.group}>
          <FolderIcon />
          Libraries
          {libraries.data && libraries.data.length > 1 && (
            <button
              type="button"
              className={styles.reorderToggle}
              aria-label={reordering ? 'Done reordering' : 'Reorder libraries'}
              title={reordering ? undefined : 'Reorder libraries, for everyone'}
              onClick={() => setReordering(!reordering)}
            >
              {reordering ? 'Done' : <ReorderIcon />}
            </button>
          )}
        </span>
        {reordering && libraries.data ? (
          <ReorderLibraries libraries={libraries.data} reload={libraries.reload} />
        ) : (
          <>
            {libraries.data?.map((l) => (
              <SidebarItem
                key={l.id}
                path={path}
                item={{
                  to: `/manage/libraries/${l.id}`,
                  label: l.name,
                  count: filesOf(l),
                  tone: 'quiet',
                  countTitle: 'Files',
                }}
              />
            ))}
            <Link
              to="/manage/libraries/new"
              className={`${styles.item} ${styles.add}`}
              aria-current={path === '/manage/libraries/new' ? 'page' : undefined}
            >
              + New library
            </Link>
          </>
        )}
        <span className={styles.group}>
          <ServerIcon />
          Server
        </span>
        {server.map((item) => (
          <SidebarItem key={item.to} item={item} path={path} />
        ))}
      </div>
    </nav>
  )
}
