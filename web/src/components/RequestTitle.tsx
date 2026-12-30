import { type FormEvent, Fragment, type ReactNode, useEffect, useId, useRef, useState } from 'react'
import {
  api,
  type Library,
  type RequestableTitle,
  type RequestScope,
  type TitleRequest,
} from '../api/client'
import { useLibraryList } from '../api/shared'
import { useApi } from '../api/useApi'
import { requestScope } from '../lib/reports'
import { itemPath } from '../lib/router'
import { CloseIcon, SearchIcon } from './Icons'
import { Link } from './Link'
import dialogStyles from './ReportProblem.module.css'
import styles from './RequestTitle.module.css'

const SCOPES: { id: RequestScope; label: string }[] = [
  { id: 'all', label: 'All seasons' },
  { id: 'season', label: 'One season' },
  { id: 'future', label: 'Only new episodes from now on' },
]

/** A dialog about one title; `children` gets the ID its heading should have. */
export function TitleDialog({
  onClose,
  children,
}: {
  onClose: () => void
  children: (headingId: string) => ReactNode
}) {
  const id = useId()
  const dialog = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    const el = dialog.current
    if (el && !el.open) {
      el.showModal()
      // To type right away, though the library may come first.
      el.querySelector('input')?.focus()
    }
  }, [])
  return (
    <dialog
      ref={dialog}
      className={`${dialogStyles.dialog} ${styles.dialog}`}
      aria-labelledby={id}
      onCancel={(e) => {
        e.preventDefault()
        onClose()
      }}
    >
      {children(id)}
      <button type="button" className={styles.close} aria-label="Close" onClick={onClose}>
        <CloseIcon />
      </button>
    </dialog>
  )
}

/** The library to ask for. Nothing to choose while there's only one. */
function PickLibrary({
  options,
  value,
  onChange,
}: {
  options: Library[]
  value: number
  onChange: (id: number) => void
}) {
  if (options.length < 2) {
    return null
  }
  return (
    <label className={dialogStyles.note}>
      Library
      <select
        className={styles.select}
        value={value}
        onChange={(e) => onChange(Number(e.target.value))}
      >
        {options.map((l) => (
          <option key={l.id} value={l.id}>
            {l.name}
          </option>
        ))}
      </select>
    </label>
  )
}

/**
 * Asks an admin for something in a library: `from`, or the one they pick first.
 * The library decides the rest: what's searched, or for a folder library that
 * they describe it.
 */
export function RequestDialog({
  query,
  library: from,
  onClose,
}: {
  query: string
  library?: Library
  onClose: () => void
}) {
  const libraries = useLibraryList()
  const [place, setPlace] = useState<number | null>(null)
  const library = from ?? libraries.data?.find((l) => l.id === place) ?? libraries.data?.[0]
  // Kept when they pick another library or go back.
  const [text, setText] = useState(query)
  const [picked, setPicked] = useState<RequestableTitle | null>(null)
  const [sent, setSent] = useState<TitleRequest | null>(null)
  return (
    <TitleDialog onClose={onClose}>
      {(id) =>
        sent ? (
          <div className={dialogStyles.body}>
            <h2 id={id}>Requested {sent.title}</h2>
            <p className={dialogStyles.sent}>
              {sent.state === 'pending'
                ? 'An admin will take a look at it.'
                : 'It’s already approved, so it’s on its way.'}
              {sent.votes > 1 && ` ${sent.votes} people want this.`}
            </p>
            <div className={dialogStyles.foot}>
              <Link to={`/requests/${sent.id}`} className={styles.link} onClick={onClose}>
                Open the request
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
        ) : picked && library ? (
          <Ask
            id={id}
            title={picked}
            library={library}
            onBack={() => setPicked(null)}
            onSent={setSent}
          />
        ) : (
          <div className={dialogStyles.body}>
            <h2 id={id}>{from ? `Request something for ${from.name}` : 'Request a title'}</h2>
            {!from && library && (
              <PickLibrary options={libraries.data ?? []} value={library.id} onChange={setPlace} />
            )}
            {!library && libraries.data && (
              <p className={dialogStyles.sent}>There’s no library to ask for yet.</p>
            )}
            {library?.kind === 'folders' && (
              <AskInWords
                key={library.id}
                library={library}
                title={text}
                onTitle={setText}
                onSent={setSent}
              />
            )}
            {library && library.kind !== 'folders' && (
              <FindTitle
                key={library.id}
                action="Request"
                query={text}
                onQuery={setText}
                library={library}
                canPick={(t) => !t.available}
                onPick={setPicked}
                onClose={onClose}
              />
            )}
          </div>
        )
      }
    </TitleDialog>
  )
}

/** How long after the last keystroke to search, and from how many characters. */
const SEARCH_DELAY_MS = 350
const SEARCH_MIN = 2

/** Searches the metadata provider while they type, for what `library` holds. */
export function FindTitle({
  action,
  query,
  onQuery,
  library,
  canPick,
  onPick,
  onClose,
}: {
  /** The button on each title: "Request", "Add". */
  action: string
  query: string
  onQuery?: (text: string) => void
  library: Library
  canPick: (title: RequestableTitle) => boolean
  onPick: (title: RequestableTitle) => void
  onClose: () => void
}) {
  const [draft, setDraft] = useState(query)
  const [q, setQ] = useState(query.trim())
  const found = useApi(q ? `requestable:${library.id}:${q}` : null, () =>
    api.requestableTitles(q, library),
  )
  const libraries = useLibraryList()
  const what = library.kind === 'movies' ? 'Movie' : 'Show'
  const typed = draft.trim()
  useEffect(() => {
    const timer = window.setTimeout(
      () => setQ(typed.length < SEARCH_MIN ? '' : typed),
      SEARCH_DELAY_MS,
    )
    return () => window.clearTimeout(timer)
  }, [typed])
  const search = (e: FormEvent) => {
    e.preventDefault()
    setQ(typed)
  }
  // The last search's titles stay, dimmed, until the next ones are here.
  const titles = q ? found.data : null
  return (
    <>
      <form role="search" className={styles.search} onSubmit={search}>
        <SearchIcon />
        <input
          type="search"
          aria-label={what}
          placeholder={what}
          value={draft}
          onChange={(e) => {
            setDraft(e.target.value)
            onQuery?.(e.target.value)
          }}
        />
      </form>
      {found.error && (
        <p className={dialogStyles.error} role="alert">
          Couldn’t search: {found.error.message}
        </p>
      )}
      {found.loading && !titles && <p className={dialogStyles.sent}>Searching…</p>}
      {titles?.length === 0 && !found.loading && (
        <p className={dialogStyles.sent}>Nothing found for “{q}”.</p>
      )}
      {titles && titles.length > 0 && (
        <ul className={styles.results} aria-label="Titles" aria-busy={found.loading}>
          {titles.map((t) => (
            <li key={`${t.kind}:${t.provider_id}`} className={styles.result}>
              <span className={styles.about}>
                <span>
                  <b>{t.title}</b>{' '}
                  <span className={styles.muted}>
                    {[t.kind === 'movie' ? 'Movie' : 'Show', t.year].filter(Boolean).join(' · ')}
                  </span>
                </span>
                {t.overview && <span className={styles.overview}>{t.overview}</span>}
                {t.item_id != null && t.library_id != null && (
                  <Link
                    to={itemPath(t.item_id, t.library_id)}
                    className={styles.link}
                    onClick={onClose}
                  >
                    Already in{' '}
                    {libraries.data?.find((l) => l.id === t.library_id)?.name ?? 'the library'}
                    {t.kind === 'movie' && !t.available && ', without a file'}
                  </Link>
                )}
              </span>
              {canPick(t) && (
                <button
                  type="button"
                  className={`${dialogStyles.button} ${styles.pick}`}
                  aria-label={`${action} ${t.title}${t.year ? ` (${t.year})` : ''}`}
                  onClick={() => onPick(t)}
                >
                  {action}
                </button>
              )}
            </li>
          ))}
        </ul>
      )}
    </>
  )
}

function Ask({
  id,
  title,
  library,
  onBack,
  onSent,
}: {
  id: string
  title: RequestableTitle
  library: Library
  onBack: () => void
  onSent: (request: TitleRequest) => void
}) {
  const show = title.kind === 'series'
  const seasons = useApi(show ? `requestable-seasons:${title.provider_id}` : null, () =>
    api.requestableSeasons(title.provider_id),
  )
  const [scope, setScope] = useState<RequestScope>('all')
  const [season, setSeason] = useState<number | null>(null)
  const [note, setNote] = useState('')
  const [sending, setSending] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const chosen = season ?? seasons.data?.find((s) => s.number > 0)?.number ?? null
  const send = async () => {
    setSending(true)
    setError(null)
    try {
      onSent(
        await api.requestTitle({
          kind: title.kind,
          provider_id: title.provider_id,
          scope: show ? scope : undefined,
          season: show && scope === 'season' ? chosen : undefined,
          note: note.trim() || undefined,
          library_id: library.id,
        }),
      )
    } catch (e) {
      setError(`Couldn’t send it: ${(e as Error).message}`)
      setSending(false)
    }
  }
  return (
    <form
      className={dialogStyles.body}
      onSubmit={(e) => {
        e.preventDefault()
        void send()
      }}
    >
      <h2 id={id}>
        Request {title.title}
        {title.year && ` (${title.year})`} for {library.name}
      </h2>
      {show && (
        <fieldset className={dialogStyles.reasons} disabled={sending}>
          <legend className="visually-hidden">How much of it</legend>
          {SCOPES.map((s) => (
            <Fragment key={s.id}>
              <label className={dialogStyles.reason}>
                <input
                  type="radio"
                  name="request-scope"
                  checked={scope === s.id}
                  onChange={() => setScope(s.id)}
                />
                {s.label}
              </label>
              {s.id === 'season' && scope === 'season' && (
                <select
                  aria-label="Season"
                  className={styles.select}
                  value={chosen ?? ''}
                  disabled={!seasons.data}
                  onChange={(e) => setSeason(Number(e.target.value))}
                >
                  {!seasons.data && <option value="">Loading seasons…</option>}
                  {seasons.data?.map((o) => (
                    <option key={o.number} value={o.number}>
                      {requestScope('season', o.number)} ({o.episodes}{' '}
                      {o.episodes === 1 ? 'episode' : 'episodes'})
                    </option>
                  ))}
                </select>
              )}
            </Fragment>
          ))}
        </fieldset>
      )}
      <label className={dialogStyles.note}>
        Comment (optional). Everyone can read it, but only admins see it’s from you.
        <textarea
          rows={3}
          maxLength={2000}
          value={note}
          disabled={sending}
          onChange={(e) => setNote(e.target.value)}
        />
      </label>
      {(error || seasons.error) && (
        <p className={dialogStyles.error} role="alert">
          {error ?? `Couldn’t load the seasons: ${seasons.error?.message}`}
        </p>
      )}
      <div className={dialogStyles.foot}>
        <button type="button" className={`${dialogStyles.button} ${styles.quiet}`} onClick={onBack}>
          Back
        </button>
        <button
          type="submit"
          className={`${dialogStyles.button} ${dialogStyles.send}`}
          disabled={sending || (show && scope === 'season' && chosen === null)}
        >
          {sending ? 'Sending…' : 'Send request'}
        </button>
      </div>
    </form>
  )
}

/** For a folder library: there's nowhere to look a title up, so they describe it. */
function AskInWords({
  library,
  title,
  onTitle,
  onSent,
}: {
  library: Library
  title: string
  onTitle: (title: string) => void
  onSent: (request: TitleRequest) => void
}) {
  const [note, setNote] = useState('')
  const [sending, setSending] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const send = async () => {
    setSending(true)
    setError(null)
    try {
      onSent(
        await api.requestTitle({
          kind: 'other',
          title,
          note: note.trim() || undefined,
          library_id: library.id,
        }),
      )
    } catch (e) {
      setError(`Couldn’t send it: ${(e as Error).message}`)
      setSending(false)
    }
  }
  return (
    <form
      className={dialogStyles.body}
      onSubmit={(e) => {
        e.preventDefault()
        void send()
      }}
    >
      <label className={dialogStyles.note}>
        What are you looking for?
        <input
          className={styles.select}
          maxLength={200}
          value={title}
          disabled={sending}
          onChange={(e) => onTitle(e.target.value)}
        />
      </label>
      <label className={dialogStyles.note}>
        Comment (optional). Everyone can read it, but only admins see it’s from you.
        <textarea
          rows={3}
          maxLength={2000}
          value={note}
          disabled={sending}
          onChange={(e) => setNote(e.target.value)}
        />
      </label>
      {error && (
        <p className={dialogStyles.error} role="alert">
          {error}
        </p>
      )}
      <div className={dialogStyles.foot}>
        <button
          type="submit"
          className={`${dialogStyles.button} ${dialogStyles.send}`}
          disabled={sending || !title.trim()}
        >
          {sending ? 'Sending…' : 'Send request'}
        </button>
      </div>
    </form>
  )
}
