import { useEffect, useRef, useState } from 'react'
import { api, type UpdateOutcome, type UpdaterState, type UpdatesView } from '../../api/client'
import { ago } from '../../lib/format'
import { CopyField, Pill, SectionCard } from './ui'
import ui from './ui.module.css'
import styles from './Updates.module.css'

const DOCS = 'https://github.com/jonastar/mediacabinet/blob/main/docs/updates.md'
const COMPOSE_UPDATE = 'docker compose pull && docker compose up -d'

const STATE_WORDS: Record<UpdaterState, string> = {
  idle: 'Idle',
  pulling: 'Downloading the new version…',
  replacing: 'Restarting the server…',
  waiting_for_health: 'Waiting for the new version to start…',
  rolling_back: 'It didn’t start; going back…',
}

const hour = (h: number) => `${String(h % 24).padStart(2, '0')}:00`

/** How the last update went. */
function LastOutcome({ last }: { last: UpdateOutcome }) {
  const versions = last.from && last.to ? ` from ${last.from} to ${last.to}` : ''
  const when = ago(last.finished_at)
  const text = {
    updated: `Updated${versions} ${when}.`,
    up_to_date: `Already up to date when last asked, ${when}.`,
    rolled_back: `The update${last.to ? ` to ${last.to}` : ''} didn’t start, so it was undone ${when}.`,
    failed: `The update${last.to ? ` to ${last.to}` : ''} failed ${when}.`,
  }[last.result]
  const bad = last.result === 'rolled_back' || last.result === 'failed'
  return (
    <div className={styles.outcome}>
      <p className={bad ? ui.error : ui.muted}>
        {text}
        {last.error && ` ${last.error}`}
      </p>
      {last.logs.length > 0 && (
        <details>
          <summary className={ui.muted}>What the new version logged</summary>
          <pre className={styles.logs}>{last.logs.join('\n')}</pre>
        </details>
      )}
    </div>
  )
}

/** What to do to update, for how this server runs. */
function HowToUpdate({
  u,
  busy,
  onInstall,
}: {
  u: UpdatesView
  busy: boolean
  onInstall: () => void
}) {
  const newest = u.newer[0]
  const status = u.updater?.status
  if (u.updater && !status) {
    return (
      <p className={ui.error} role="alert">
        {u.updater.error}
      </p>
    )
  }
  if (status) {
    if (status.state !== 'idle') {
      return (
        <div className={ui.row}>
          <Pill tone="blue">{STATE_WORDS[status.state]}</Pill>
          <span className={ui.muted}>This page reloads when the new version is up.</span>
        </div>
      )
    }
    if (status.problem) {
      return <p className={ui.hint}>{status.problem}</p>
    }
    if (u.installable) {
      return (
        <div className={styles.install}>
          <div className={ui.row}>
            <button
              type="button"
              className={`${ui.button} ${ui.primary}`}
              disabled={busy}
              onClick={onInstall}
            >
              Update to {u.installable} now
            </button>
          </div>
          <p className={u.watching ? ui.hint : ui.muted}>
            {u.watching
              ? `${u.watching === 1 ? '1 stream is' : `${u.watching} streams are`} playing now. `
              : ''}
            The server restarts, which stops anything playing for a minute or so. If the new version
            doesn’t start, the updater goes back to this one.
          </p>
        </div>
      )
    }
    if (newest && status.target) {
      return (
        <p className={ui.muted}>
          This container runs the tag <code>{status.target.tag}</code>, which doesn’t get{' '}
          {newest.version}. Use <code>latest</code> to get every release.
        </p>
      )
    }
    return null
  }
  if (!newest) {
    return null
  }
  if (u.install === 'docker') {
    return (
      <div className={styles.install}>
        <p className={ui.muted}>In the folder with your compose file:</p>
        <CopyField value={COMPOSE_UPDATE} />
        <p className={ui.muted}>
          Or let Media Cabinet update itself, by hand or on its own: add the updater, as{' '}
          <a href={DOCS} target="_blank" rel="noreferrer">
            the updates guide
          </a>{' '}
          shows.
        </p>
      </div>
    )
  }
  return (
    <p className={ui.muted}>
      Download {newest.version} for your system from{' '}
      <a href={newest.url} target="_blank" rel="noreferrer">
        its release page
      </a>
      , and replace this server’s files with it. Settings and the database stay as they are.
    </p>
  )
}

/** Installing updates on their own, in a window. */
function Automatic({ u, onChanged }: { u: UpdatesView; onChanged: () => void }) {
  const [error, setError] = useState<string | null>(null)
  const save = async (changes: { auto_update?: boolean; auto_update_hour?: number }) => {
    try {
      await api.updateServerSettings(changes)
      setError(null)
      onChanged()
    } catch (e) {
      setError((e as Error).message)
    }
  }
  const usable = Boolean(u.updater?.status && u.check_enabled)
  return (
    <div className={styles.automatic}>
      <label
        className={ui.check}
        title={usable ? undefined : 'Needs the updater, and checking for updates'}
      >
        <input
          type="checkbox"
          checked={u.auto_update}
          disabled={!usable && !u.auto_update}
          onChange={(e) => save({ auto_update: e.target.checked })}
        />
        <span>
          Install updates on their own
          <span className={ui.muted}>
            Between {hour(u.auto_update_hour)} and {hour(u.auto_update_hour + 2)} server time (it’s{' '}
            {u.server_time} there now), once nothing is playing. A version that failed to start
            isn’t tried again.
          </span>
        </span>
      </label>
      {u.auto_update && (
        <label className={`${ui.field} ${styles.hour}`}>
          Starting at
          <select
            className={ui.select}
            value={u.auto_update_hour}
            onChange={(e) => save({ auto_update_hour: Number(e.target.value) })}
          >
            {Array.from({ length: 24 }, (_, h) => (
              <option key={h} value={h}>
                {hour(h)}
              </option>
            ))}
          </select>
        </label>
      )}
      {error && (
        <p className={ui.error} role="alert">
          {error}
        </p>
      )}
    </div>
  )
}

/** Manage → General → Updates. */
export function Updates({ updates: u, onReload }: { updates: UpdatesView; onReload: () => void }) {
  const [checking, setChecking] = useState(false)
  const [installing, setInstalling] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const startedAt = useRef<number | null>(null)
  const state = u.updater?.status?.state ?? 'idle'
  const running = installing || state !== 'idle'
  const current = u.current

  // While an update runs, keep asking; the server goes away and comes back as
  // the new version, or as this one if it was undone.
  useEffect(() => {
    if (!running) {
      return
    }
    const timer = window.setInterval(async () => {
      try {
        const now = await api.updates()
        if (now.current !== current) {
          window.location.reload()
          return
        }
        const last = now.updater?.status?.last
        const done =
          now.updater?.status?.state === 'idle' &&
          last &&
          startedAt.current !== null &&
          last.started_at >= startedAt.current - 5
        if (done || (!installing && now.updater?.status?.state === 'idle')) {
          setInstalling(false)
          onReload()
        }
      } catch {
        // The server is restarting.
      }
    }, 3000)
    return () => window.clearInterval(timer)
  }, [running, installing, current, onReload])

  const check = async () => {
    setChecking(true)
    setError(null)
    try {
      await api.checkUpdates()
      onReload()
    } catch (e) {
      setError((e as Error).message)
    } finally {
      setChecking(false)
    }
  }
  const install = async () => {
    setError(null)
    setInstalling(true)
    startedAt.current = Math.floor(Date.now() / 1000)
    try {
      await api.installUpdate()
    } catch (e) {
      setInstalling(false)
      setError((e as Error).message)
    }
  }

  const newest = u.newer[0]
  const pill = !u.check_enabled ? (
    <Pill>Checking off</Pill>
  ) : newest ? (
    <Pill tone="amber">{newest.version} is out</Pill>
  ) : u.checked_at ? (
    <Pill tone="green">Up to date</Pill>
  ) : null
  const last = u.updater?.status?.last

  return (
    <SectionCard
      id="updates"
      title="Updates"
      description="New versions of Media Cabinet, and getting them."
      aside={pill}
    >
      <div className={ui.section}>
        <div className={styles.version}>
          <p className={ui.muted}>
            This server runs <b>{u.current}</b>.{' '}
            {!u.check_enabled
              ? 'CABINET_UPDATE_CHECK=false turns checking for new versions off.'
              : u.checked_at
                ? `Checked ${ago(u.checked_at)}.`
                : 'Not checked yet.'}
          </p>
          {u.check_enabled && (
            <button
              type="button"
              className={`${ui.button} ${ui.small}`}
              disabled={checking}
              onClick={check}
            >
              {checking ? 'Checking…' : 'Check now'}
            </button>
          )}
        </div>
        {u.check_error && (
          <p className={ui.error} role="alert">
            Checking failed: {u.check_error}
          </p>
        )}
        {u.newer.length > 0 && (
          <div className={styles.releases}>
            {u.newer.map((r) => (
              <details key={r.version} className={styles.release} open={r === newest}>
                <summary>
                  <b>{r.version}</b>
                  {r.published_at && (
                    <span className={ui.muted}>
                      {' '}
                      · {new Date(r.published_at).toLocaleDateString()}
                    </span>
                  )}
                </summary>
                <pre className={styles.notes}>{r.notes || 'No notes.'}</pre>
                <a href={r.url} target="_blank" rel="noreferrer" className={ui.muted}>
                  Release page
                </a>
              </details>
            ))}
          </div>
        )}
        <HowToUpdate u={u} busy={running} onInstall={install} />
        {error && (
          <p className={ui.error} role="alert">
            {error}
          </p>
        )}
        {last && !running && <LastOutcome last={last} />}
        {u.updater?.outdated && (
          <p className={ui.hint}>
            The updater is {u.updater.status?.version}, older than this server. It doesn’t update
            itself: <code>docker compose pull updater && docker compose up -d updater</code>
          </p>
        )}
        {u.updater && <Automatic u={u} onChanged={onReload} />}
      </div>
    </SectionCard>
  )
}
