import { useState } from 'react'
import { api, type Acquisition, type FetcherResult, type Plugin } from '../api/client'
import { useApi } from '../api/useApi'
import { languageList } from '../core/labels'
import { searchers } from '../lib/fetchers'
import { bytes, resolution } from '../lib/format'
import { useLiveEvents } from '../lib/live'
import { acquisitionLabel } from '../lib/wording'
import { SidePanel } from '../pages/manage/ui'
import ui from '../pages/manage/ui.module.css'
import styles from './Find.module.css'

function Result({ result, onGet }: { result: FetcherResult; onGet: () => Promise<void> }) {
  const [busy, setBusy] = useState(false)
  const meta = [
    resolution(result.height),
    result.size == null ? null : bytes(result.size),
    result.note,
  ].filter(Boolean)
  const audio = languageList(result.audio_languages)
  const subtitles = languageList(result.subtitle_languages)
  const languages = [audio && `Audio: ${audio}`, subtitles && `Subtitles: ${subtitles}`].filter(
    Boolean,
  )
  return (
    <li className={styles.result}>
      <span className={styles.text}>
        {result.url ? (
          <a href={result.url} target="_blank" rel="noreferrer" className={styles.title}>
            {result.title}
          </a>
        ) : (
          <span className={styles.title}>{result.title}</span>
        )}
        {meta.length > 0 && <span className={ui.muted}>{meta.join(' · ')}</span>}
        {languages.length > 0 && <span className={ui.muted}>{languages.join(' · ')}</span>}
      </span>
      <button
        type="button"
        className={`${ui.button} ${ui.small}`}
        aria-label={`Get ${result.title}`}
        disabled={busy}
        onClick={async () => {
          setBusy(true)
          await onGet()
          setBusy(false)
        }}
      >
        Get
      </button>
    </li>
  )
}

/** One plugin's results, and how it's doing with the item. Searches by itself. */
function Fetcher({
  plugin,
  itemId,
  report,
}: {
  plugin: Plugin
  itemId: number
  report: Acquisition | undefined
}) {
  const found = useApi(plugin.connected ? `find:${plugin.id}:${itemId}` : null, () =>
    api.fetcherSearch(itemId, plugin.id),
  )
  const [error, setError] = useState<string | null>(null)
  const [searching, setSearching] = useState(false)
  const attempt = async (action: () => Promise<void>) => {
    setError(null)
    try {
      await action()
    } catch (e) {
      setError((e as Error).message)
    }
  }
  const again = async () => {
    setError(null)
    setSearching(true)
    await found.reload()
    setSearching(false)
  }
  const busy = found.loading || searching
  const working = report && ['queued', 'active', 'importing'].includes(report.state)
  return (
    <section className={ui.section} aria-label={plugin.name}>
      <div className={ui.sectionHead}>
        <h2>{plugin.name}</h2>
        {plugin.connected && (
          <button type="button" className={ui.textButton} disabled={busy} onClick={again}>
            Search again
          </button>
        )}
      </div>
      {report && (
        <div className={styles.report} role="status">
          <span className={report.state === 'failed' ? ui.bad : undefined}>
            {acquisitionLabel(report)}
          </span>
          {working && plugin.about?.capabilities.fetcher?.cancel && (
            <button
              type="button"
              className={ui.textButton}
              onClick={() => attempt(() => api.fetcherCancel(itemId, plugin.id))}
            >
              Cancel
            </button>
          )}
        </div>
      )}
      {error && (
        <p className={ui.error} role="alert">
          {error}
        </p>
      )}
      {!plugin.connected && <p className={ui.muted}>Not connected.</p>}
      {busy && <p className={ui.muted}>Searching…</p>}
      {!busy && found.error && (
        <p className={ui.error} role="alert">
          {found.error.message}
        </p>
      )}
      {!busy && !found.error && found.data?.results.length === 0 && (
        <p className={ui.muted}>Nothing found.</p>
      )}
      {!busy && !found.error && found.data && found.data.results.length > 0 && (
        <ul className={ui.rows}>
          {found.data.results.map((r) => (
            <Result
              key={r.id}
              result={r}
              onGet={() => attempt(() => api.fetcherPick(itemId, plugin.id, r.id))}
            />
          ))}
        </ul>
      )}
    </section>
  )
}

function FindPanel({
  itemId,
  title,
  onClose,
}: {
  itemId: number
  title: string
  onClose: () => void
}) {
  const plugins = useApi('plugins', api.plugins)
  const item = useApi(`item:${itemId}`, () => api.item(itemId))
  useLiveEvents(['acquisition.changed', 'link.created'], item.reload)
  return (
    <SidePanel title={`Find ${title}`} onClose={onClose}>
      {plugins.error && (
        <p className={ui.error} role="alert">
          {plugins.error.message}
        </p>
      )}
      {searchers(plugins.data).map((p) => (
        <Fetcher
          key={p.id}
          plugin={p}
          itemId={itemId}
          report={item.data?.acquisitions.find((a) => a.source === p.source && !a.stale)}
        />
      ))}
    </SidePanel>
  )
}

/** Searches the plugins for an episode or movie. Show it when `useCanFind` says so. */
export function FindButton({
  itemId,
  title,
  className,
}: {
  itemId: number
  title: string
  className?: string
}) {
  const [open, setOpen] = useState(false)
  return (
    <>
      <button
        type="button"
        className={className}
        aria-label={`Find ${title}`}
        onClick={() => setOpen(true)}
      >
        Find
      </button>
      {open && <FindPanel itemId={itemId} title={title} onClose={() => setOpen(false)} />}
    </>
  )
}
