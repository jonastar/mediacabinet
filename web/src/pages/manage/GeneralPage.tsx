import { useState } from 'react'
import tmdbLogo from '../../assets/tmdb.svg'
import {
  api,
  type MotdTone,
  type ServerSettings,
  type ServerSettingsChanges,
} from '../../api/client'
import { useApi } from '../../api/useApi'
import { MotdStrip } from '../../components/MotdBanner'
import { Segmented } from '../../components/Segmented'
import { Failed, Loading } from '../../components/Status'
import { useLiveEvents } from '../../lib/live'
import { ManageFrame, Pill, SectionCard } from './ui'
import { Updates } from './Updates'
import ui from './ui.module.css'

const NAME_MAX = 60
const MOTD_MAX = 500
const DEFAULT_NAME = 'Media Cabinet'

const TONES: { value: MotdTone; label: string }[] = [
  { value: 'info', label: 'News' },
  { value: 'warning', label: 'Warning' },
]

/** Saves `changes`; the error to show, or null. */
async function save(changes: ServerSettingsChanges): Promise<string | null> {
  try {
    await api.updateServerSettings(changes)
    return null
  } catch (e) {
    return (e as Error).message
  }
}

function Saved({ show }: { show: boolean }) {
  return show ? <Pill tone="green">Saved</Pill> : null
}

/** The server's name and public address. */
function Identity({
  settings: s,
  saved,
  onSaved,
}: {
  settings: ServerSettings
  saved: boolean
  onSaved: () => void
}) {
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
  const dirty = Object.keys(changes).length > 0
  const submit = async () => {
    setBusy(true)
    const failed = await save(changes)
    setBusy(false)
    setError(failed)
    if (!failed) {
      onSaved()
    }
  }
  const elsewhere = s.public_url && s.public_url !== s.request_url
  return (
    <SectionCard id="server" title="Server" aside={<Saved show={saved && !dirty} />}>
      <form
        className={ui.section}
        onSubmit={(e) => {
          e.preventDefault()
          submit()
        }}
      >
        <label className={ui.field}>
          Name
          <input
            className={ui.input}
            value={name}
            maxLength={NAME_MAX}
            placeholder={DEFAULT_NAME}
            disabled={s.name_from_env}
            onChange={(e) => setName(e.target.value)}
          />
          <span className={ui.muted}>
            Shown in the browser tab and on the apps’ connect screen.
            {s.name_from_env && ' Set by CABINET_SERVER_NAME.'}
          </span>
        </label>
        <label className={ui.field}>
          Public address
          <input
            className={ui.input}
            type="url"
            inputMode="url"
            value={url}
            placeholder={s.request_url}
            disabled={s.public_url_from_env}
            onChange={(e) => setUrl(e.target.value)}
          />
          <span className={ui.muted}>
            The address people reach this server at, such as https://media.example.com. Sign-in
            redirects, pairing links and the URLs for Sonarr and Radarr start with it. Leave it
            blank to use whichever address each visit comes in on.
            {s.public_url_from_env && ' Set by CABINET_PUBLIC_URL.'}
          </span>
        </label>
        {!s.public_url && !s.public_url_from_env && url.trim() !== s.request_url && (
          <div className={ui.row}>
            <button
              type="button"
              className={`${ui.button} ${ui.small}`}
              onClick={() => setUrl(s.request_url)}
            >
              Use {s.request_url}
            </button>
          </div>
        )}
        {elsewhere && (
          <p className={ui.hint}>
            You’re on {s.request_url}, not the public address. If sign-in providers or other apps
            were set up with this one, update them too.
          </p>
        )}
        {error && (
          <p className={ui.error} role="alert">
            {error}
          </p>
        )}
        <div className={ui.cardFooter}>
          <button type="submit" className={`${ui.button} ${ui.primary}`} disabled={!dirty || busy}>
            Save
          </button>
        </div>
      </form>
    </SectionCard>
  )
}

/** The banner at the top of the page. */
function Banner({
  settings: s,
  saved,
  onSaved,
}: {
  settings: ServerSettings
  saved: boolean
  onSaved: () => void
}) {
  const [message, setMessage] = useState(s.motd ?? '')
  const [tone, setTone] = useState<MotdTone>(s.motd_tone)
  // A new message would be dated today.
  const [openedAt] = useState(() => Math.floor(Date.now() / 1000))
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const dirty = message.trim() !== (s.motd ?? '') || (message.trim() !== '' && tone !== s.motd_tone)
  const submit = async (changes: ServerSettingsChanges) => {
    setBusy(true)
    const failed = await save(changes)
    setBusy(false)
    setError(failed)
    if (!failed) {
      onSaved()
    }
  }
  return (
    <SectionCard
      id="motd"
      title="Banner"
      description="A message at the top of every page for everyone signed in, such as planned downtime. Each person can dismiss it; changing it shows it again."
      aside={
        <>
          <Saved show={saved && !dirty} />
          {s.motd && !dirty && <Pill tone="teal">Showing</Pill>}
        </>
      }
    >
      <form
        className={ui.section}
        onSubmit={(e) => {
          e.preventDefault()
          submit({ motd: message, motd_tone: tone })
        }}
      >
        <label className={ui.field}>
          Message
          <textarea
            className={ui.input}
            rows={3}
            value={message}
            maxLength={MOTD_MAX}
            placeholder="Down for an upgrade on Sunday from 10:00, back by noon."
            onChange={(e) => setMessage(e.target.value)}
          />
          <span className={ui.muted}>
            Plain text; web addresses become links. {message.length}/{MOTD_MAX}
          </span>
        </label>
        <Segmented label="Look" variant="pills" value={tone} onChange={setTone} options={TONES} />
        {message.trim() && (
          <div className={ui.field}>
            Preview
            <MotdStrip
              motd={{
                message: message.trim(),
                tone,
                changed_at: dirty ? openedAt : (s.motd_changed_at ?? openedAt),
              }}
            />
          </div>
        )}
        {error && (
          <p className={ui.error} role="alert">
            {error}
          </p>
        )}
        <div className={ui.cardFooter}>
          {s.motd && (
            <button
              type="button"
              className={ui.button}
              disabled={busy}
              onClick={() => submit({ motd: '' })}
            >
              Remove banner
            </button>
          )}
          <button type="submit" className={`${ui.button} ${ui.primary}`} disabled={!dirty || busy}>
            {s.motd || !message.trim() ? 'Save' : 'Show banner'}
          </button>
        </div>
      </form>
    </SectionCard>
  )
}

/** Which pages everyone sees. Saves on change. */
function Pages({ settings: s, onSaved }: { settings: ServerSettings; onSaved: () => void }) {
  const [error, setError] = useState<string | null>(null)
  const toggle = async (show: boolean) => {
    const failed = await save({ show_calendar: show })
    setError(failed)
    if (!failed) {
      onSaved()
    }
  }
  return (
    <SectionCard id="pages" title="Pages" description="What everyone sees in the web app.">
      <div className={ui.section}>
        <label className={ui.check}>
          <input
            type="checkbox"
            checked={s.show_calendar}
            onChange={(e) => toggle(e.target.checked)}
          />
          <span>
            Show the calendar
            <span className={ui.muted}>The Calendar page, and the week of airings on Home.</span>
          </span>
        </label>
        {error && (
          <p className={ui.error} role="alert">
            {error}
          </p>
        )}
      </div>
    </SectionCard>
  )
}

/** Work the server does in the background. Saves on change. */
function Background({ settings: s, onSaved }: { settings: ServerSettings; onSaved: () => void }) {
  const [error, setError] = useState<string | null>(null)
  const toggle = async (on: boolean) => {
    const failed = await save({ trickplay: on })
    setError(failed)
    if (!failed) {
      onSaved()
    }
  }
  return (
    <SectionCard
      id="background"
      title="Background work"
      description="What the server makes on its own after each scan."
    >
      <div className={ui.section}>
        <label className={ui.check}>
          <input type="checkbox" checked={s.trickplay} onChange={(e) => toggle(e.target.checked)} />
          <span>
            Make preview frames for scrubbing
            <span className={ui.muted}>
              A small picture over the timeline while you scrub, in every player. About 2 to 3 MB
              per hour of video.
            </span>
          </span>
        </label>
        {error && (
          <p className={ui.error} role="alert">
            {error}
          </p>
        )}
      </div>
    </SectionCard>
  )
}

/** Whether people can write to the developers. Saves on change. */
function Feedback({ settings: s, onSaved }: { settings: ServerSettings; onSaved: () => void }) {
  const [error, setError] = useState<string | null>(null)
  const toggle = async (on: boolean) => {
    const failed = await save({ feedback: on })
    setError(failed)
    if (!failed) {
      onSaved()
    }
  }
  return (
    <SectionCard id="feedback" title="Feedback">
      <div className={ui.section}>
        <label className={ui.check}>
          <input type="checkbox" checked={s.feedback} onChange={(e) => toggle(e.target.checked)} />
          <span>
            Let users send feedback to the developers
            <span className={ui.muted}>
              Messages go to mediacabinet.tv and to a private repository on GitHub. Turning this off
              keeps what was already sent, but new replies stop arriving.
            </span>
          </span>
        </label>
        {error && (
          <p className={ui.error} role="alert">
            {error}
          </p>
        )}
      </div>
    </SectionCard>
  )
}

/** Where the data comes from, as TMDB's terms ask (logo and notice). */
function Credits() {
  return (
    <SectionCard id="credits" title="Credits">
      <div className={ui.row}>
        <a href="https://www.themoviedb.org/" target="_blank" rel="noreferrer">
          <img src={tmdbLogo} alt="TMDB" width={137} height={18} />
        </a>
        <p className={ui.muted}>
          Titles, artwork and people come from TMDB. This product uses TMDB and the TMDB APIs but is
          not endorsed, certified, or otherwise approved by TMDB.
        </p>
      </div>
    </SectionCard>
  )
}

/** Manage → General: settings for the whole server. */
export function GeneralPage() {
  const settings = useApi('server-settings', api.serverSettings)
  const updates = useApi('updates', api.updates)
  useLiveEvents(['server.changed'], settings.reload)
  useLiveEvents(['update.available', 'server.changed'], updates.reload)
  const [saved, setSaved] = useState<'server' | 'motd' | null>(null)
  const s = settings.data
  const done = (card: 'server' | 'motd') => () => {
    setSaved(card)
    settings.reload()
  }
  return (
    <ManageFrame title="General">
      {settings.error && <Failed error={settings.error} onRetry={settings.reload} />}
      {!s && !settings.error && <Loading />}
      {s && (
        <>
          {/* Keyed on what's saved, so a saved form starts again from the server's version. */}
          <Identity
            key={`${s.name}|${s.public_url}`}
            settings={s}
            saved={saved === 'server'}
            onSaved={done('server')}
          />
          <Banner
            key={`${s.motd}|${s.motd_tone}`}
            settings={s}
            saved={saved === 'motd'}
            onSaved={done('motd')}
          />
          <Pages settings={s} onSaved={settings.reload} />
          <Background settings={s} onSaved={settings.reload} />
          <Feedback settings={s} onSaved={settings.reload} />
          {updates.error && <Failed error={updates.error} onRetry={updates.reload} />}
          {updates.data && <Updates updates={updates.data} onReload={updates.reload} />}
        </>
      )}
      <Credits />
    </ManageFrame>
  )
}
