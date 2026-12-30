import { useState } from 'react'
import {
  api,
  artworkUrl,
  type ActivityEntry,
  type ComingUp,
  type ContinueItem,
  type Home,
  type HomeLibrary,
  type ItemRef,
} from '../api/client'
import { heroBackground } from '../lib/artwork'
import { useLiveEvents } from '../lib/live'
import { episodePath, folderPath, itemPath } from '../lib/router'
import { useApi } from '../api/useApi'
import { PlayIcon } from '../components/Icons'
import { CoverImage } from '../components/Artwork'
import { MoviePoster, Poster } from '../components/Poster'
import { Progress } from '../components/Progress'
import { Failed, Loading } from '../components/Status'
import { ago, airDay, minutesLeft, progress, seriesTone } from '../lib/format'
import { type Mode, useMode } from '../lib/prefs'
import { Link } from '../components/Link'
import { ActivityList } from '../components/ActivityFeed'
import { useUser } from '../lib/session'
import { useShowCalendar } from '../lib/serverInfo'
import styles from './HomePage.module.css'
import { episodeLine } from '../core/episode'
import { LOCALE } from '../core/locale'

const RAIL_LIMIT = 12
const ADDED_LIMIT = 12

/** `49 min left`, or for an episode that isn't started, how far into the series it is. */
function leftLine(c: ContinueItem) {
  const left = minutesLeft(c.runtime_seconds, c.position_seconds)
  if (left) {
    return `${left} min left`
  }
  if (!c.episode) {
    return null
  }
  const n = c.episode.number
  return n?.season === 1 && n.number === 1 ? 'Start series' : 'Up next'
}

export function HomePage() {
  const [mode] = useMode()
  const showCalendar = useShowCalendar()
  const home = useApi('home', api.home)
  useLiveEvents(
    [
      'file.added',
      'file.missing',
      'link.created',
      'item.added',
      'item.wanted',
      'item.unwanted',
      'match.needs_review',
      'acquisition.changed',
      'scan.finished',
      'libraries.reordered',
    ],
    home.reload,
    1000,
  )
  if (home.error) {
    return <Failed error={home.error} onRetry={home.reload} />
  }
  if (!home.data) {
    return <Loading />
  }
  const data = home.data
  return (
    <div className={styles.page}>
      <UpNext home={data} />
      {showCalendar && <ThisWeek home={data} />}
      <RecentlyAdded home={data} />
      <FriendsWatching />
      {data.libraries.map((l) => (
        <LibraryRail key={l.id} library={l} mode={mode} />
      ))}
      {data.libraries.length === 0 && (
        <p className={styles.empty}>No libraries yet. Add one to get started.</p>
      )}
    </div>
  )
}

/** One library's section: the first of its series or movies, and a link to all of them. */
function LibraryRail({ library: l, mode }: { library: HomeLibrary; mode: Mode }) {
  const count = l.series.length + l.movies.length
  const heading = `home-library-${l.id}`
  return (
    <section aria-labelledby={heading} className={styles.section}>
      <div className={styles.sectionHead}>
        <h2 id={heading}>{l.name}</h2>
        {count > RAIL_LIMIT && (
          <Link to={folderPath(l.id, '')} className={styles.seeAll}>
            See all {count}
          </Link>
        )}
      </div>
      {count === 0 ? (
        <p className={styles.empty}>Nothing here yet.</p>
      ) : (
        <div className={`${styles.rail} ${styles.posterRail}`}>
          {l.series.slice(0, RAIL_LIMIT).map((s) => (
            <Poster key={s.id} series={s} mode={mode} />
          ))}
          {l.movies.slice(0, RAIL_LIMIT).map((m) => (
            <MoviePoster key={m.id} movie={m} mode={mode} />
          ))}
        </div>
      )}
    </section>
  )
}

const allSeries = (home: Home) => home.libraries.flatMap((l) => l.series)
const allMovies = (home: Home) => home.libraries.flatMap((l) => l.movies)

/** The series' backdrop, or the movie's own; a frame from the video when it has none. */
function backdropOf(home: Home, c: ContinueItem) {
  if (c.series_id == null) {
    const movie = { id: c.item_id, artwork: c.artwork }
    return artworkUrl(movie, 'backdrop') ?? artworkUrl(movie, 'thumbnail')
  }
  const show = allSeries(home).find((s) => s.id === c.series_id)
  return show ? artworkUrl(show, 'backdrop') : null
}

/** The next episode of each series in progress and started movies, most recently watched first. Hidden while there's nothing. */
function UpNext({ home }: { home: Home }) {
  if (home.keep_watching.length === 0) {
    return null
  }
  return (
    <section aria-labelledby="home-up-next" className={styles.section}>
      <div className={styles.sectionHead}>
        <h2 id="home-up-next">Up next</h2>
      </div>
      <div className={`${styles.rail} ${styles.upNextRail}`}>
        {home.keep_watching.slice(0, RAIL_LIMIT).map((c) => (
          <UpNextCard key={c.series_id ?? c.item_id} item={c} home={home} />
        ))}
      </div>
    </section>
  )
}

function UpNextCard({ item: c, home }: { item: ContinueItem; home: Home }) {
  const episode = c.episode ? episodeLine(c.episode) : null
  const page =
    c.series_id == null
      ? itemPath(c.item_id, c.library_id)
      : episodePath(c.series_id, c.item_id, c.library_id)
  return (
    <div className={styles.upNextCard}>
      <Link
        to={page}
        className={styles.upNextLink}
        aria-label={[c.title, episode].filter(Boolean).join(' · ')}
      >
        <span
          className={styles.still}
          style={{
            background: heroBackground(backdropOf(home, c), seriesTone(c.title)),
          }}
        >
          <Progress value={progress(c.runtime_seconds, c.position_seconds, false)} />
        </span>
        <span className={styles.stack}>
          <b className={styles.clip}>{c.title}</b>
          <span className={`${styles.muted} ${styles.clip}`}>
            {[episode, c.year, leftLine(c), c.view_name].filter(Boolean).join(' · ')}
          </span>
        </span>
      </Link>
      {/* Beside the card's link rather than in it: playing skips the page. */}
      <Link
        to={`/play/${c.item_id}`}
        className={styles.play}
        aria-label={[c.position_seconds > 0 ? 'Resume' : 'Play', c.title, episode]
          .filter(Boolean)
          .join(' ')}
        title={c.position_seconds > 0 ? 'Resume' : 'Play'}
      >
        <PlayIcon />
      </Link>
    </div>
  )
}

const WEEK_DAYS = 8
const DAY_MS = 24 * 3600 * 1000
const weekdayShort = new Intl.DateTimeFormat(LOCALE, { weekday: 'short' })

/** Yesterday, today and the six days after, each with what airs that day. */
function weekDays(home: Home, now: Date) {
  const start = new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1)
  const days = Array.from({ length: WEEK_DAYS }, (_, i) => {
    const date = new Date(start.getTime() + i * DAY_MS + 12 * 3600 * 1000)
    const day = new Date(date.getFullYear(), date.getMonth(), date.getDate())
    return { date: day, today: i === 1, episodes: [] as ComingUp[] }
  })
  const byDay = new Map(days.map((d) => [d.date.toDateString(), d]))
  for (const u of [...home.recently_aired, ...home.coming_up]) {
    const date = airDay(u.episode.airs_at ?? 0, u.episode.airs_time_known)
    byDay.get(date.toDateString())?.episodes.push(u)
  }
  return days
}

/** What aired yesterday and airs over the coming week, a column per day. */
function ThisWeek({ home }: { home: Home }) {
  const [now] = useState(() => new Date())
  const days = weekDays(home, now)
  return (
    <section aria-labelledby="home-week" className={styles.section}>
      <div className={styles.sectionHead}>
        <h2 id="home-week">This week</h2>
        <Link to="/calendar" className={styles.seeAll}>
          Calendar
        </Link>
      </div>
      <ol className={styles.week}>
        {days.map((d) => (
          <li
            key={d.date.toDateString()}
            className={[
              styles.weekDay,
              d.today ? styles.today : '',
              d.episodes.length > 0 ? styles.airing : '',
            ].join(' ')}
            aria-current={d.today ? 'date' : undefined}
          >
            <span className={styles.dayLabel}>
              {weekdayShort.format(d.date)} <b>{d.date.getDate()}</b>
            </span>
            {d.episodes.map((u) => (
              <Link
                key={u.episode.item_id}
                to={episodePath(u.series_id, u.episode.item_id, u.library_id)}
                className={styles.weekEpisode}
              >
                <b>{u.series_title}</b>
                <span>{episodeLine(u.episode)}</span>
              </Link>
            ))}
          </li>
        ))}
      </ol>
    </section>
  )
}

interface Added {
  item: ItemRef
  at: number
  episodes: number
}

/** The latest addition per series or movie, with the episodes added since. */
function latestAdditions(entries: ActivityEntry[]): Added[] {
  const out = new Map<string, Added>()
  for (const entry of entries) {
    const item = entry.item
    if (!item) {
      continue
    }
    const key = `${item.kind}:${item.id}`
    const items = (entry.payload as { items?: unknown }).items
    const count = Array.isArray(items) ? items.length : 0
    const seen = out.get(key)
    if (seen) {
      seen.episodes += count
    } else {
      out.set(key, { item, at: entry.at, episodes: count })
    }
  }
  return [...out.values()].slice(0, ADDED_LIMIT)
}

function RecentlyAdded({ home }: { home: Home }) {
  const added = useApi('home-added', () => api.activity({ kinds: 'items_added', limit: 30 }))
  useLiveEvents(['activity.added'], added.reload, 1000)
  const additions = latestAdditions(added.data?.entries ?? [])
  if (additions.length === 0) {
    return null
  }
  return (
    <section aria-labelledby="home-added" className={styles.section}>
      <div className={styles.sectionHead}>
        <h2 id="home-added">Recently added</h2>
        <Link to="/activity" className={styles.seeAll}>
          Activity
        </Link>
      </div>
      <div className={`${styles.rail} ${styles.addedRail}`}>
        {additions.map(({ item, at, episodes }) => {
          const movie = item.kind === 'movie'
          const summary = movie
            ? allMovies(home).find((m) => m.id === item.id)
            : allSeries(home).find((s) => s.id === item.id)
          const poster = summary ? artworkUrl(summary, 'poster') : null
          return (
            <Link
              key={`${item.kind}:${item.id}`}
              to={itemPath(item.id, item.library_id)}
              className={styles.added}
            >
              <span className={styles.addedArt} style={{ background: seriesTone(item.title) }}>
                <CoverImage src={poster} alt={item.title} />
                {!movie && episodes > 0 && (
                  <span className={styles.badge}>
                    {episodes} {episodes === 1 ? 'ep' : 'eps'}
                  </span>
                )}
                {!poster && <span className={styles.addedTitle}>{item.title}</span>}
              </span>
              <span className={styles.muted}>Added {ago(at)}</span>
            </Link>
          )
        })}
      </div>
    </section>
  )
}

const FEED_LENGTH = 5

/** What other people watched. Hidden while there's nothing. */
function FriendsWatching() {
  const me = useUser()
  const watching = useApi('home-watching', () =>
    api.activity({ kinds: 'watched,stopped_watching', limit: 20 }),
  )
  useLiveEvents(['activity.added'], watching.reload, 1000)
  const friends = (watching.data?.entries ?? [])
    .filter((e) => e.actor?.id !== me.id)
    .slice(0, FEED_LENGTH)
  if (friends.length === 0) {
    return null
  }
  return (
    <section aria-labelledby="home-friends" className={`${styles.section} ${styles.friends}`}>
      <h2 id="home-friends">Friends are watching</h2>
      <ActivityList entries={friends} empty="" />
    </section>
  )
}
