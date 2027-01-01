import { useId, useState } from 'react'
import {
  api,
  type Acquisition,
  type AcquisitionGroupCounts,
  type Episode,
  type FetcherResult,
  type FoundEpisode,
  type PickedEpisode,
  type Plugin,
} from '../api/client'
import { useApi } from '../api/useApi'
import { languageList } from '../core/labels'
import { betterReplaced, packChoices, packLabel, plural } from '../core/packs'
import { groupLabel, groupState, packSearchers, searchers } from '../lib/fetchers'
import { bytes, resolution } from '../lib/format'
import { useLiveEvents } from '../lib/live'
import { acquisitionLabel } from '../lib/wording'
import { SidePanel } from '../pages/manage/ui'
import ui from '../pages/manage/ui.module.css'
import styles from './Find.module.css'

/** What's being looked for: an episode or movie, or some of a series' episodes. */
type Target = { itemId: number } | { seriesId: number; episodes: number[] }

/** What to get from a pack. */
function PackPicker({
  result,
  episodes,
  asked,
  busy,
  onGet,
  onCancel,
}: {
  result: FetcherResult
  episodes: FoundEpisode[]
  asked: number | null
  busy: boolean
  onGet: (episodes: PickedEpisode[]) => void
  onCancel: () => void
}) {
  const { choices, initial, underWay } = packChoices(episodes, asked)
  const [key, setKey] = useState(initial)
  const chosen = choices.find((c) => c.key === key)
  const better = chosen ? betterReplaced(chosen.episodes, episodes, result.height) : 0
  const name = useId()
  return (
    <div className={styles.picker}>
      {choices.length > 0 && (
        <fieldset className={styles.choices}>
          <legend className={styles.legend}>What to get from {result.title}</legend>
          {choices.map((c) => (
            <label key={c.key} className={styles.choice}>
              <input
                type="radio"
                name={name}
                checked={c.key === key}
                onChange={() => setKey(c.key)}
              />
              {c.label}
            </label>
          ))}
        </fieldset>
      )}
      {underWay > 0 && (
        <p className={ui.muted}>
          {choices.length === 0
            ? 'All of it is on its way already.'
            : `${underWay} on ${underWay === 1 ? 'its' : 'their'} way already, so left out.`}
        </p>
      )}
      {better > 0 && (
        <p className={styles.warning} role="status">
          {better} of the files you’d replace {better === 1 ? 'is' : 'are'} better than{' '}
          {resolution(result.height)}.
        </p>
      )}
      <div className={styles.pickerActions}>
        {choices.length > 0 && (
          <button
            type="button"
            className={`${ui.button} ${ui.small} ${ui.primary}`}
            disabled={busy || !chosen}
            onClick={() => chosen && onGet(chosen.episodes)}
          >
            Get {chosen ? plural(chosen.episodes.length, 'episode') : 'episodes'}
          </button>
        )}
        <button type="button" className={`${ui.button} ${ui.small}`} onClick={onCancel}>
          Never mind
        </button>
      </div>
    </div>
  )
}

function Result({
  result,
  known,
  asked,
  onGet,
}: {
  result: FetcherResult
  /** The episodes that packs have. */
  known: FoundEpisode[]
  /** The episode Find was on, if it was on one. */
  asked: number | null
  onGet: (episodes?: PickedEpisode[]) => Promise<void>
}) {
  const [busy, setBusy] = useState(false)
  const [choosing, setChoosing] = useState(false)
  const { covers } = result
  const inside = new Set(covers?.episodes)
  const episodes = known.filter((e) => inside.has(e.item_id))
  // One missing episode leaves nothing to choose.
  const simple = episodes.length === 1 && !episodes[0].has_file && !episodes[0].in_progress
  const meta = [
    covers && packLabel(covers, episodes),
    resolution(result.height),
    result.size == null ? null : bytes(result.size),
    result.note,
  ].filter(Boolean)
  const audio = languageList(result.audio_languages)
  const subtitles = languageList(result.subtitle_languages)
  const languages = [audio && `Audio: ${audio}`, subtitles && `Subtitles: ${subtitles}`].filter(
    Boolean,
  )
  const get = async (picked?: PickedEpisode[]) => {
    setBusy(true)
    await onGet(picked)
    setBusy(false)
    setChoosing(false)
  }
  return (
    <li>
      <div className={styles.result}>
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
          aria-expanded={covers && !simple ? choosing : undefined}
          disabled={busy}
          onClick={() => {
            if (!covers) {
              void get()
            } else if (simple) {
              void get([{ item_id: episodes[0].item_id, replace: false }])
            } else {
              setChoosing(!choosing)
            }
          }}
        >
          {covers && !simple ? 'Get…' : 'Get'}
        </button>
      </div>
      {choosing && (
        <PackPicker
          result={result}
          episodes={episodes}
          asked={asked}
          busy={busy}
          onGet={get}
          onCancel={() => setChoosing(false)}
        />
      )}
    </li>
  )
}

/** How a plugin is doing with something, and a way to stop it. */
function Report({
  label,
  failed,
  cancel,
  onCancel,
}: {
  label: string
  failed: boolean
  /** The button's text, when it can be stopped. */
  cancel: string | null
  onCancel: () => void
}) {
  return (
    <div className={styles.report} role="status">
      <span className={failed ? ui.bad : undefined}>{label}</span>
      {cancel && (
        <button type="button" className={ui.textButton} onClick={onCancel}>
          {cancel}
        </button>
      )}
    </div>
  )
}

/** One plugin's results, and how it's doing. Searches by itself. */
function Fetcher({
  plugin,
  target,
  report,
  groups,
}: {
  plugin: Plugin
  target: Target
  /** On the episode or movie Find is on. */
  report?: Acquisition
  /** What it's getting of the series Find is on. */
  groups?: AcquisitionGroupCounts[]
}) {
  const key =
    'itemId' in target
      ? `find:${plugin.id}:${target.itemId}`
      : `find:${plugin.id}:series:${target.seriesId}:${target.episodes.join(',')}`
  const found = useApi(plugin.connected ? key : null, () =>
    'itemId' in target
      ? api.fetcherSearch(target.itemId, plugin.id)
      : api.fetcherSearchSeries(target.seriesId, plugin.id, target.episodes),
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
  const canCancel = plugin.about?.capabilities.fetcher?.cancel ?? false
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
      {report && 'itemId' in target && (
        <Report
          label={acquisitionLabel(report)}
          failed={report.state === 'failed'}
          cancel={working && canCancel ? (report.group ? 'Cancel this episode' : 'Cancel') : null}
          onCancel={() => attempt(() => api.fetcherCancel(target.itemId, plugin.id))}
        />
      )}
      {groups?.map((g) => (
        <Report
          key={g.id}
          label={`${g.title}: ${groupLabel(g)}`}
          failed={groupState(g) === 'failed'}
          cancel={groupState(g) === 'progress' && canCancel ? 'Cancel' : null}
          onCancel={() => attempt(() => api.fetcherCancelGroup(plugin.id, g.id))}
        />
      ))}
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
              known={found.data?.episodes ?? []}
              asked={'itemId' in target ? target.itemId : null}
              onGet={(episodes) =>
                attempt(() => api.fetcherPick(target, plugin.id, r.id, episodes))
              }
            />
          ))}
        </ul>
      )}
    </section>
  )
}

function PluginsError({ error }: { error: Error | null }) {
  return (
    error && (
      <p className={ui.error} role="alert">
        {error.message}
      </p>
    )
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
      <PluginsError error={plugins.error} />
      {searchers(plugins.data).map((p) => (
        <Fetcher
          key={p.id}
          plugin={p}
          target={{ itemId }}
          report={item.data?.acquisitions.find((a) => a.source === p.source && !a.stale)}
        />
      ))}
    </SidePanel>
  )
}

function FindEpisodesPanel({
  seriesId,
  episodes,
  title,
  onClose,
}: {
  seriesId: number
  episodes: number[]
  title: string
  onClose: () => void
}) {
  const plugins = useApi('plugins', api.plugins)
  const incoming = useApi('acquisitions:1000', () => api.acquisitions(1000))
  useLiveEvents(['acquisition.changed'], incoming.reload)
  // As they were when it opened: what arrives meanwhile mustn't search again.
  const [target] = useState({ seriesId, episodes })
  const groupsOf = (source: string) => {
    const ids = new Set(
      incoming.data?.items
        .filter((i) => i.series_id === seriesId && i.acquisition.source === source)
        .map((i) => i.acquisition.group?.id),
    )
    return incoming.data?.groups.filter((g) => g.source === source && ids.has(g.id))
  }
  return (
    <SidePanel title={title} onClose={onClose}>
      <PluginsError error={plugins.error} />
      {packSearchers(plugins.data).map((p) => (
        <Fetcher key={p.id} plugin={p} target={target} groups={groupsOf(p.source)} />
      ))}
    </SidePanel>
  )
}

/**
 * Searches the plugins for several episodes of a series. `name` is what they're
 * of: a season, or the series. Show it when `useCanFindPacks` says so.
 */
export function FindEpisodesButton({
  seriesId,
  name,
  episodes,
  className,
}: {
  seriesId: number
  name: string
  /** Those that are out. */
  episodes: Episode[]
  className?: string
}) {
  const [open, setOpen] = useState(false)
  const missing = episodes.filter((e) => e.presence === 'absent')
  // An ordering can have an episode twice.
  const ids = [...new Set((missing.length > 0 ? missing : episodes).map((e) => e.item_id))]
  if (ids.length === 0) {
    return null
  }
  const label = missing.length > 0 ? 'Find missing episodes' : 'Find'
  const full = missing.length > 0 ? `Find missing episodes of ${name}` : `Find ${name}`
  return (
    <>
      <button type="button" className={className} aria-label={full} onClick={() => setOpen(true)}>
        {label}
      </button>
      {open && (
        <FindEpisodesPanel
          seriesId={seriesId}
          episodes={ids}
          title={full}
          onClose={() => setOpen(false)}
        />
      )}
    </>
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
