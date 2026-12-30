import { useState } from 'react'
import {
  api,
  type ImportReport,
  type Library,
  type MonitorMode,
  type RequestableTitle,
} from '../api/client'
import { useApi } from '../api/useApi'
import { itemPath } from '../lib/router'
import { useUser } from '../lib/session'
import { Link } from './Link'
import { FindTitle, RequestDialog, TitleDialog } from './RequestTitle'
import page from '../pages/Page.module.css'
import dialogStyles from './ReportProblem.module.css'
import styles from './RequestTitle.module.css'

const MODES: { id: MonitorMode; label: string }[] = [
  { id: 'all', label: 'All episodes' },
  { id: 'future', label: 'Only new episodes from now on' },
  { id: 'none', label: 'Nothing for now' },
]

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
              onBack={() => setPicked(null)}
              onAdded={(item) => {
                setAdded(item)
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

function Options({
  id,
  title,
  library,
  onBack,
  onAdded,
}: {
  id: string
  title: RequestableTitle
  library: Library
  onBack: () => void
  onAdded: (item: number) => void
}) {
  const show = title.kind === 'series'
  const profiles = useApi('quality-profiles', api.qualityProfiles)
  const [mode, setMode] = useState<MonitorMode>('all')
  const [profile, setProfile] = useState<number | null>(library.quality_profile_id ?? null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const add = async () => {
    setBusy(true)
    setError(null)
    try {
      const report: ImportReport = await api.addTitle(title.kind, {
        provider_id: title.provider_id,
        library_id: library.id,
        monitored: mode === 'all',
        mode: show ? mode : undefined,
        quality_profile_id: profile,
      })
      onAdded(report.item_id)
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
        void add()
      }}
    >
      <h2 id={id}>
        Add {title.title}
        {title.year && ` (${title.year})`}
      </h2>
      {show ? (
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
          Put it in Wanted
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
