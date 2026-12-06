import { type ReactNode, useState } from 'react'
import {
  api,
  type Library,
  type LibraryKind,
  type ServerSettings,
  type ServerSettingsChanges,
} from '../api/client'
import { useApi } from '../api/useApi'
import { Brand } from '../components/Brand'
import { CheckIcon, FolderIcon, MoviesIcon, SettingsIcon, TvIcon } from '../components/Icons'
import { Failed, Loading } from '../components/Status'
import { navigate, useQueryParam } from '../lib/router'
import { FolderList } from './libraries/FolderList'
import { count, filesOf, kindLabel, rootStatus } from './libraries/roots'
import { useLibraries } from './libraries/useLibraries'
import ui from './manage/ui.module.css'
import styles from './OnboardPage.module.css'

type Step = 'libraries' | 'server' | 'done'

const STEPS: { id: Step; label: string }[] = [
  { id: 'libraries', label: 'Libraries' },
  { id: 'server', label: 'Server' },
  { id: 'done', label: 'Done' },
]

const KINDS: {
  kind: LibraryKind
  label: string
  title: string
  note: string
  name: string
  icon: ReactNode
}[] = [
  {
    kind: 'tv',
    label: 'TV shows',
    title: 'New TV library',
    note: 'Series with seasons and episodes, matched to TMDB.',
    name: 'TV Shows',
    icon: <TvIcon />,
  },
  {
    kind: 'movies',
    label: 'Movies',
    title: 'New movie library',
    note: 'One folder or file per film, matched to TMDB.',
    name: 'Movies',
    icon: <MoviesIcon />,
  },
  {
    kind: 'folders',
    label: 'Plain folders',
    title: 'New plain folder library',
    note: 'Browse folders as they are. Nothing is fetched or changed.',
    name: 'Home Videos',
    icon: <FolderIcon />,
  },
]

const kindOf = (kind: string) => KINDS.find((k) => k.kind === kind) ?? KINDS[0]

const goTo = (step: Step) => navigate(step === 'libraries' ? '/onboard' : `/onboard?step=${step}`)

/**
 * The first admin's setup, at `/onboard`: libraries and their folders, the
 * server's name and address, then where to find everything else. Admins are
 * sent here until they complete or skip it; it stays reachable after.
 */
export function OnboardPage({ onDone }: { onDone: (to: string) => Promise<void> }) {
  const param = useQueryParam('step')
  const step: Step = param === 'server' || param === 'done' ? param : 'libraries'
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  const complete = async (to: string) => {
    setBusy(true)
    setError(null)
    try {
      await api.updateServerSettings({ onboarded: true })
      await onDone(to)
    } catch (e) {
      setError((e as Error).message)
      setBusy(false)
    }
  }

  const current = STEPS.findIndex((s) => s.id === step)
  return (
    <main className={styles.page}>
      <div className={styles.inner}>
        <header className={styles.header}>
          <span className={styles.brand}>
            <Brand />
          </span>
          <ol className={styles.steps} aria-label="Setup steps">
            {STEPS.map((s, i) => (
              <li
                key={s.id}
                aria-current={i === current ? 'step' : undefined}
                className={i < current ? styles.passed : undefined}
              >
                <span className={styles.number}>{i < current ? <CheckIcon /> : i + 1}</span>
                {s.label}
              </li>
            ))}
          </ol>
        </header>
        {step === 'libraries' && <LibrariesStep busy={busy} onSkip={() => complete('/')} />}
        {step === 'server' && <ServerStep />}
        {step === 'done' && <DoneStep busy={busy} onComplete={complete} />}
        {error && (
          <p className={ui.error} role="alert">
            {error}
          </p>
        )}
      </div>
    </main>
  )
}

/** Step 1: make libraries, then add their folders. */
function LibrariesStep({ busy, onSkip }: { busy: boolean; onSkip: () => void }) {
  const libraries = useLibraries()
  // The kind of library being made, its form showing.
  const [making, setMaking] = useState<LibraryKind | null>(null)
  // The library whose folders are open, and whether a folder is being added to it.
  const [open, setOpen] = useState<number | null>(null)
  const [adding, setAdding] = useState(false)
  const list = libraries.data ?? []

  const created = async (library: Library) => {
    setMaking(null)
    setOpen(library.id)
    setAdding(true)
    await libraries.reload()
  }

  const openFolders = (id: number | null, add = false) => {
    setOpen(id)
    setAdding(add)
  }

  return (
    <>
      <h1 className={styles.title}>Add your libraries</h1>
      {libraries.error && <Failed error={libraries.error} onRetry={libraries.reload} />}
      {!libraries.data && !libraries.error && <Loading />}

      {list.length > 0 && (
        <ul className={styles.libraries}>
          {list.map((l) => (
            <li key={l.id} className={styles.library}>
              <div className={styles.libraryHead}>
                <span className={styles.kindIcon}>{kindOf(l.kind).icon}</span>
                <div className={styles.libraryText}>
                  <h2>{l.name}</h2>
                  <span className={ui.muted}>
                    {kindLabel(l)} ·{' '}
                    {l.roots.length ? count(l.roots.length, 'folder') : 'no folders yet'}
                  </span>
                </div>
                {open === l.id ? (
                  <button
                    type="button"
                    className={`${ui.button} ${ui.small}`}
                    onClick={() => openFolders(null)}
                  >
                    Done with {l.name}
                  </button>
                ) : (
                  <button
                    type="button"
                    className={`${ui.button} ${ui.small}`}
                    onClick={() => openFolders(l.id, l.roots.length === 0)}
                  >
                    {l.roots.length ? 'Folders' : 'Add a folder'}
                  </button>
                )}
              </div>
              {open === l.id && (
                <FolderList
                  library={l}
                  adding={adding}
                  onAdding={setAdding}
                  onChanged={libraries.reload}
                />
              )}
            </li>
          ))}
        </ul>
      )}

      {making ? (
        <NewLibrary kind={making} onCreated={created} onCancel={() => setMaking(null)} />
      ) : list.length === 0 ? (
        libraries.data && (
          <div className={styles.kinds}>
            {KINDS.map((k) => (
              <button
                key={k.kind}
                type="button"
                className={styles.kind}
                onClick={() => setMaking(k.kind)}
              >
                <span className={styles.kindIcon}>{k.icon}</span>
                <strong>{k.label}</strong>
                <span>{k.note}</span>
              </button>
            ))}
          </div>
        )
      ) : (
        <div className={styles.another} role="group" aria-label="Add another library">
          <span className={ui.muted}>Add another</span>
          {KINDS.map((k) => (
            <button
              key={k.kind}
              type="button"
              className={styles.chip}
              onClick={() => {
                openFolders(null)
                setMaking(k.kind)
              }}
            >
              <span aria-hidden="true">+</span> {k.label}
            </button>
          ))}
        </div>
      )}

      <footer className={styles.footer}>
        <button type="button" className={styles.skip} disabled={busy} onClick={onSkip}>
          Skip setup
        </button>
        <span className={styles.footerEnd}>
          {list.some((l) => l.roots.some((r) => r.scanning)) && (
            <span className={ui.muted}>Scans carry on while you continue.</span>
          )}
          <button
            type="button"
            className={`${ui.button} ${list.length ? ui.primary : ''}`}
            onClick={() => goTo('server')}
          >
            {list.length ? 'Next' : 'Next without a library'}
          </button>
        </span>
      </footer>
    </>
  )
}

/** A library from its name and kind; its folders come after. */
function NewLibrary({
  kind,
  onCreated,
  onCancel,
}: {
  kind: LibraryKind
  onCreated: (library: Library) => void
  onCancel: () => void
}) {
  const info = kindOf(kind)
  const [name, setName] = useState(info.name)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const create = async () => {
    setBusy(true)
    setError(null)
    try {
      onCreated(await api.createLibrary(name.trim(), kind))
    } catch (e) {
      setError((e as Error).message)
      setBusy(false)
    }
  }
  return (
    <form
      className={styles.card}
      aria-labelledby="new-library"
      onSubmit={(e) => {
        e.preventDefault()
        create()
      }}
    >
      <div className={styles.libraryHead}>
        <span className={styles.kindIcon}>{info.icon}</span>
        <h2 id="new-library">{info.title}</h2>
      </div>
      <label className={ui.field}>
        Name
        <input
          className={ui.input}
          value={name}
          maxLength={60}
          autoFocus
          onChange={(e) => setName(e.target.value)}
        />
      </label>
      {error && (
        <p className={ui.error} role="alert">
          {error}
        </p>
      )}
      <div className={ui.row}>
        <button
          type="submit"
          className={`${ui.button} ${ui.primary}`}
          disabled={!name.trim() || busy}
        >
          Create library
        </button>
        <button type="button" className={ui.button} onClick={onCancel}>
          Cancel
        </button>
        <span className={ui.muted}>You add its folders next.</span>
      </div>
    </form>
  )
}

/** Step 2: what the server is called and where people reach it; both optional. */
function ServerStep() {
  const settings = useApi('server-settings', api.serverSettings)
  return (
    <>
      <div>
        <h1 className={styles.title}>Name your server</h1>
        <p className={styles.lead}>
          Both are optional. Leave them as they are if you’re not sure; you can set them any time in
          Manage → General.
        </p>
      </div>
      {settings.error && <Failed error={settings.error} onRetry={settings.reload} />}
      {!settings.data && !settings.error && <Loading />}
      {settings.data && <ServerForm settings={settings.data} />}
    </>
  )
}

function Optional() {
  return <span className={styles.optional}>Optional</span>
}

function ServerForm({ settings: s }: { settings: ServerSettings }) {
  const [name, setName] = useState(s.name)
  const [url, setUrl] = useState(s.public_url ?? '')
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const changes: ServerSettingsChanges = {}
  if (!s.name_from_env && name.trim() !== s.name) {
    changes.name = name
  }
  if (!s.public_url_from_env && url.trim() !== (s.public_url ?? '')) {
    changes.public_url = url
  }
  const next = async () => {
    if (Object.keys(changes).length > 0) {
      setBusy(true)
      setError(null)
      try {
        await api.updateServerSettings(changes)
      } catch (e) {
        setError((e as Error).message)
        setBusy(false)
        return
      }
    }
    goTo('done')
  }
  return (
    <form
      className={styles.card}
      onSubmit={(e) => {
        e.preventDefault()
        next()
      }}
    >
      <label className={ui.field}>
        <span className={styles.labelRow}>
          Name <Optional />
        </span>
        <input
          className={ui.input}
          value={name}
          maxLength={60}
          placeholder="Media Cabinet"
          disabled={s.name_from_env}
          onChange={(e) => setName(e.target.value)}
        />
        <span className={ui.muted}>
          Shown in the browser tab and when the apps connect.
          {s.name_from_env && ' Set by CABINET_SERVER_NAME.'}
        </span>
      </label>
      <div className={ui.field}>
        <label htmlFor="public-url" className={styles.labelRow}>
          Public address <Optional />
        </label>
        <div className={ui.row}>
          <input
            id="public-url"
            className={`${ui.input} ${styles.grow}`}
            type="url"
            inputMode="url"
            value={url}
            placeholder="https://media.example.com"
            disabled={s.public_url_from_env}
            onChange={(e) => setUrl(e.target.value)}
          />
          {!s.public_url_from_env && url.trim() !== s.request_url && (
            <button
              type="button"
              className={`${ui.button} ${ui.small}`}
              onClick={() => setUrl(s.request_url)}
            >
              Use {s.request_url}
            </button>
          )}
        </div>
        <span className={ui.muted}>
          Where people reach this server from outside, for sign-in and pairing links. Leave it blank
          if you only use it at home.
          {s.public_url_from_env && ' Set by CABINET_PUBLIC_URL.'}
        </span>
      </div>
      {error && (
        <p className={ui.error} role="alert">
          {error}
        </p>
      )}
      <footer className={styles.footer}>
        <button type="button" className={ui.button} onClick={() => goTo('libraries')}>
          Back
        </button>
        <button type="submit" className={`${ui.button} ${ui.primary}`} disabled={busy}>
          Next
        </button>
      </footer>
    </form>
  )
}

/** How a library's first scan is going, in a line, with a bar while there's a total. */
function ScanLine({ library }: { library: Library }) {
  const scanning = library.roots.find((r) => r.scanning)
  const progress = scanning?.scanning
  const share = progress && progress.total > 0 ? progress.done / progress.total : null
  let text: string
  let tone: string
  if (library.roots.length === 0) {
    text = 'No folders yet. Add them in Manage.'
    tone = ''
  } else if (scanning) {
    text = rootStatus(scanning).text
    tone = styles.busy
  } else {
    text = `${count(filesOf(library), 'file')}, scanned`
    tone = styles.ok
  }
  return (
    <li className={styles.scanLine}>
      <strong>{library.name}</strong>
      <span className={styles.bar} aria-hidden="true">
        {scanning ? (
          <span
            className={styles.fill}
            style={{ width: share === null ? '15%' : `${Math.max(4, share * 100)}%` }}
          />
        ) : (
          library.roots.length > 0 && <span className={`${styles.fill} ${styles.full}`} />
        )}
      </span>
      <span className={`${styles.scanText} ${tone}`}>{text}</span>
    </li>
  )
}

/** Step 3: what's happening now, and where everything else is. */
function DoneStep({ busy, onComplete }: { busy: boolean; onComplete: (to: string) => void }) {
  const libraries = useLibraries()
  const list = libraries.data ?? []
  const scanning = list.some((l) => l.roots.some((r) => r.scanning))
  return (
    <>
      <div>
        <h1 className={styles.title}>You’re all set</h1>
        <p className={styles.lead}>
          {scanning
            ? 'Your libraries are scanning in the background. Titles appear on the home page as they’re found, so it may look sparse for the first few minutes.'
            : list.length
              ? 'Your libraries are scanned and ready to browse.'
              : 'There are no libraries yet. Add them any time in Manage.'}
        </p>
      </div>

      {list.length > 0 && (
        <ul className={styles.scans} aria-label="Scanning">
          {list.map((l) => (
            <ScanLine key={l.id} library={l} />
          ))}
        </ul>
      )}

      <section className={styles.card} aria-labelledby="manage-info">
        <div>
          <h2 id="manage-info">Everything else is in Manage</h2>
          <p className={ui.muted}>
            Libraries and folders, users, transcoding, tasks and the server’s own settings. Only
            admins see it, in the bar at the top of every page.
          </p>
        </div>
        <span className={styles.manageChip} aria-hidden="true">
          <SettingsIcon />
          Manage
        </span>
      </section>

      <ul className={styles.tips}>
        <li>
          <strong>Add people</strong>
          <span>Manage → Users &amp; sign-in adds accounts and sign-in with other services.</span>
        </li>
        <li>
          <strong>Watch on a TV or phone</strong>
          <span>Open the app, then type the code it shows on your Account page.</span>
        </li>
        <li>
          <strong>Fix a title or match</strong>
          <span>Turn on Edit mode on any series or movie page.</span>
        </li>
        <li>
          <strong>See this again</strong>
          <span>
            This setup stays at <code>/onboard</code>.
          </span>
        </li>
      </ul>

      <footer className={styles.footer}>
        <button type="button" className={ui.button} onClick={() => goTo('server')}>
          Back
        </button>
        <span className={styles.footerEnd}>
          <button
            type="button"
            className={ui.button}
            disabled={busy}
            onClick={() => onComplete('/manage')}
          >
            Open Manage
          </button>
          <button
            type="button"
            className={`${ui.button} ${ui.primary}`}
            disabled={busy}
            onClick={() => onComplete('/')}
          >
            Complete setup
          </button>
        </span>
      </footer>
    </>
  )
}
