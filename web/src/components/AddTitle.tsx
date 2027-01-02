import { useEffect, useRef, useState } from 'react'
import {
  api,
  type ImportReport,
  type Library,
  type MonitorMode,
  type RequestableTitle,
} from '../api/client'
import { useApi } from '../api/useApi'
import { isOut, seasonOf } from '../core/episode'
import { useCanFind, useCanFindPacks } from '../lib/fetchers'
import { itemPath } from '../lib/router'
import { useUser } from '../lib/session'
import { FindEpisodesPanel, FindPanel } from './Find'
import { Link } from './Link'
import { FindTitle, RequestDialog, TitleDialog } from './RequestTitle'
import ui from '../pages/manage/ui.module.css'
import page from '../pages/Page.module.css'
import dialogStyles from './ReportProblem.module.css'
import styles from './RequestTitle.module.css'

const MODES: { id: MonitorMode; label: string }[] = [
  { id: 'all', label: 'All episodes' },
  { id: 'future', label: 'Only new episodes from now on' },
  { id: 'none', label: 'Nothing for now' },
]

/** A title that was added, and what to search the plugins for. */
interface Search {
  title: RequestableTitle
  itemId: number
  /** A show's episodes that are out; null for a movie. */
  episodes: number[] | null
  /** Puts it in Wanted, if that was chosen. */
  want: (() => Promise<unknown>) | null
}

/** Whether it's released, or a show has started. No date means not yet. */
function isReleased(title: RequestableTitle) {
  return title.released_at != null && title.released_at * 1000 <= Date.now()
}

/** A library's name, with adding a title for admins and asking for one for others. */
export function LibraryHeader({ library, onAdded }: { library: Library; onAdded?: () => void }) {
  const { role } = useUser()
  const [open, setOpen] = useState(false)
  const folders = library.kind === 'folders'
  const what = folders ? 'video' : library.kind === 'movies' ? 'movie' : 'show'
  // What a folder library holds is what's on disk, so there's nothing to add by hand.
  const adds = role === 'admin' && !folders
  const close = () => setOpen(false)
  return (
    <header className={page.head}>
      <h1 className={page.title}>{library.name}</h1>
      {role !== 'guest' && (
        <button type="button" className={page.more} onClick={() => setOpen(true)}>
          {adds ? `Add a ${what}` : `Request a ${what}`}
        </button>
      )}
      {open && adds && <AddDialog library={library} onClose={close} onAdded={onAdded} />}
      {open && !adds && <RequestDialog query="" library={library} onClose={close} />}
    </header>
  )
}

/** Looks a title up and adds it to the library, without any files yet. */
function AddDialog({
  library,
  onClose,
  onAdded,
}: {
  library: Library
  onClose: () => void
  onAdded?: () => void
}) {
  const [picked, setPicked] = useState<RequestableTitle | null>(null)
  const [added, setAdded] = useState<number | null>(null)
  const [search, setSearch] = useState<Search | null>(null)
  // Asked here, so the button is there when they've picked a title.
  const findsMovies = useCanFind(library.kind === 'movies')
  const findsPacks = useCanFindPacks(library.kind === 'tv')
  if (search) {
    return <SearchAdded search={search} onClose={onClose} />
  }
  return (
    <TitleDialog onClose={onClose}>
      {(id) => {
        if (picked && added !== null) {
          return (
            <div className={dialogStyles.body}>
              <h2 id={id}>
                {picked.title} is in {library.name}
              </h2>
              <p className={dialogStyles.sent}>It has no files yet.</p>
              <div className={dialogStyles.foot}>
                <Link to={itemPath(added, library.id)} className={styles.link} onClick={onClose}>
                  Open it
                </Link>
                <button
                  type="button"
                  className={`${dialogStyles.button} ${dialogStyles.send}`}
                  onClick={onClose}
                >
                  Done
                </button>
              </div>
            </div>
          )
        }
        if (picked) {
          return (
            <Options
              id={id}
              title={picked}
              library={library}
              // Nothing to find before it's out.
              canSearch={(findsMovies || findsPacks) && isReleased(picked)}
              onBack={() => setPicked(null)}
              onAdded={(item) => {
                setAdded(item)
                onAdded?.()
              }}
              onSearch={(s) => {
                setSearch(s)
                onAdded?.()
              }}
            />
          )
        }
        return (
          <div className={dialogStyles.body}>
            <h2 id={id}>Add to {library.name}</h2>
            <FindTitle
              action="Add"
              query=""
              library={library}
              // Adding it again would reset what it monitors.
              canPick={(t) => t.library_id !== library.id}
              onPick={setPicked}
              onClose={onClose}
            />
          </div>
        )
      }}
    </TitleDialog>
  )
}

/**
 * Searches the plugins for a title that was just added. It goes in Wanted once
 * something is picked or the panel closes: a plugin that gets wanted items by
 * itself could otherwise get it while they're still choosing.
 */
function SearchAdded({ search, onClose }: { search: Search; onClose: () => void }) {
  const [state, setState] = useState<'idle' | 'busy' | 'failed'>('idle')
  const [error, setError] = useState('')
  const wanting = useRef<Promise<boolean> | null>(null)
  /** Once, also when they pick and close right after. Answers whether it worked. */
  const want = () => {
    const { want: put } = search
    if (!put) {
      return Promise.resolve(true)
    }
    wanting.current ??= (async () => {
      setState('busy')
      try {
        await put()
        setState('idle')
        return true
      } catch (e) {
        wanting.current = null
        setError((e as Error).message)
        setState('failed')
        return false
      }
    })()
    return wanting.current
  }
  const close = async () => {
    // Closing again after it failed leaves it out.
    if (state === 'failed' || (await want())) {
      onClose()
    }
  }
  const note = (
    <>
      {state === 'busy' && (
        <p className={dialogStyles.sent} role="status">
          Putting it in Wanted…
        </p>
      )}
      {state === 'failed' && (
        <p className={dialogStyles.error} role="alert">
          It’s added, but couldn’t be put in Wanted: {error}{' '}
          <button type="button" className={ui.textButton} onClick={() => void want()}>
            Try again
          </button>
        </p>
      )}
    </>
  )
  const shared = { note, onPicked: () => void want(), onClose: () => void close() }
  const { title, itemId, episodes } = search
  if (episodes) {
    return (
      <FindEpisodesPanel
        seriesId={itemId}
        episodes={episodes}
        title={`Find missing episodes of ${title.title}`}
        {...shared}
      />
    )
  }
  return <FindPanel itemId={itemId} title={title.title} {...shared} />
}

/** The checkbox for Wanted, which only lists what's out. */
function wantedLabel(show: boolean, released: boolean) {
  if (show) {
    return 'Put episodes in Wanted as they come out'
  }
  return released ? 'Put it in Wanted' : 'Put it in Wanted when it’s out'
}

/** A show's episodes that are out and have no file. */
async function missingEpisodes(series: number) {
  const { entries } = await api.episodes(series)
  const out = entries.filter((e) => e.presence === 'absent' && isOut(e) && seasonOf(e.number) !== 0)
  // An ordering can have an episode twice.
  return [...new Set(out.map((e) => e.item_id))]
}

function Options({
  id,
  title,
  library,
  canSearch,
  onBack,
  onAdded,
  onSearch,
}: {
  id: string
  title: RequestableTitle
  library: Library
  /** Whether a plugin can search for it. */
  canSearch: boolean
  onBack: () => void
  onAdded: (item: number) => void
  onSearch: (search: Search) => void
}) {
  const show = title.kind === 'series'
  const released = isReleased(title)
  const profiles = useApi('quality-profiles', api.qualityProfiles)
  const [mode, setMode] = useState<MonitorMode>('all')
  const [profile, setProfile] = useState<number | null>(library.quality_profile_id ?? null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const closed = useRef(false)
  useEffect(() => {
    closed.current = false
    return () => {
      closed.current = true
    }
  }, [])
  const send = (wanted: MonitorMode): Promise<ImportReport> =>
    api.addTitle(title.kind, {
      provider_id: title.provider_id,
      library_id: library.id,
      monitored: wanted === 'all',
      mode: show ? wanted : undefined,
      quality_profile_id: profile,
    })
  const add = async (search: boolean) => {
    setBusy(true)
    setError(null)
    try {
      if (!search) {
        onAdded((await send(mode)).item_id)
        return
      }
      const { item_id: itemId } = await send('none')
      // Adding it again, not only monitoring it, approves the requests it covers.
      const want = mode === 'none' ? null : () => send(mode)
      let episodes: number[] | null = null
      if (show && !closed.current) {
        episodes = await missingEpisodes(itemId).catch((e: unknown) => {
          if (closed.current) {
            return null
          }
          throw e
        })
      }
      // Nothing to search for, or they closed it meanwhile: no panel to put it in Wanted.
      if (closed.current || episodes?.length === 0) {
        await want?.()
        onAdded(itemId)
        return
      }
      onSearch({ title, itemId, episodes, want })
    } catch (e) {
      setError(`Couldn’t add it: ${(e as Error).message}`)
      setBusy(false)
    }
  }
  return (
    <form
      className={dialogStyles.body}
      onSubmit={(e) => {
        e.preventDefault()
        void add(false)
      }}
    >
      <h2 id={id}>
        Add {title.title}
        {title.year && ` (${title.year})`}
      </h2>
      {show && released ? (
        <fieldset className={dialogStyles.reasons} disabled={busy}>
          <legend className={styles.legend}>Put in Wanted</legend>
          {MODES.map((m) => (
            <label key={m.id} className={dialogStyles.reason}>
              <input
                type="radio"
                name="add-mode"
                checked={mode === m.id}
                onChange={() => setMode(m.id)}
              />
              {m.label}
            </label>
          ))}
        </fieldset>
      ) : (
        <label className={dialogStyles.reason}>
          <input
            type="checkbox"
            checked={mode === 'all'}
            disabled={busy}
            onChange={(e) => setMode(e.target.checked ? 'all' : 'none')}
          />
          {wantedLabel(show, released)}
        </label>
      )}
      <label className={dialogStyles.note}>
        Quality profile
        <select
          className={styles.select}
          value={profile ?? ''}
          disabled={busy || !profiles.data}
          onChange={(e) => setProfile(e.target.value === '' ? null : Number(e.target.value))}
        >
          <option value="">None</option>
          {profiles.data?.map((p) => (
            <option key={p.id} value={p.id}>
              {p.name}
            </option>
          ))}
        </select>
      </label>
      {error && (
        <p className={dialogStyles.error} role="alert">
          {error}
        </p>
      )}
      <div className={dialogStyles.foot}>
        <button
          type="button"
          className={`${dialogStyles.button} ${styles.quiet}`}
          disabled={busy}
          onClick={onBack}
        >
          Back
        </button>
        {canSearch && (
          <button
            type="button"
            className={dialogStyles.button}
            disabled={busy}
            onClick={() => void add(true)}
          >
            Add and search
          </button>
        )}
        <button
          type="submit"
          className={`${dialogStyles.button} ${dialogStyles.send}`}
          disabled={busy}
        >
          {busy ? 'Adding…' : `Add to ${library.name}`}
        </button>
      </div>
    </form>
  )
}
