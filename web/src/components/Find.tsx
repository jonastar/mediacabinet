import { type ReactNode, useId, useState } from 'react'
import {
  api,
  type Acquisition,
  type AcquisitionGroupCounts,
  type Episode,
  type FetcherResult,
  type FoundEpisode,
  type ItemAcquisition,
  type PickedEpisode,
  type Plugin,
} from '../api/client'
import { useApi } from '../api/useApi'
import { languageList } from '../core/labels'
import { betterReplaced, packChoices, packLabel, picked, plural } from '../core/packs'
import { groupLabel, groupState, packSearchers, searchers } from '../lib/fetchers'
import { bytes, resolution } from '../lib/format'
import { useLiveEvents } from '../lib/live'
import { groupRetrier, retrier } from '../lib/retry'
import { acquisitionLabel } from '../lib/wording'
import { SidePanel } from '../pages/manage/ui'
import ui from '../pages/manage/ui.module.css'
import styles from './Find.module.css'
import { FailureText } from './Retry'

/** What's being looked for: an episode or movie, or some of a series' episodes. */
type Target = { itemId: number } | { seriesId: number; episodes: number[] }

/** The file the episode or movie Find is on has already. */
type Owned = Pick<FoundEpisode, 'has_file' | 'best_height'>

/** What was chosen for a result: episodes of a pack, or what to do with the file there is. */
type Choice = { episodes?: PickedEpisode[]; replace?: boolean }

/** What to get from a pack, and whether files that are there already are kept. */
function Picker({
  result,
  episodes,
  asked,
  owned,
  busy,
  onGet,
  onCancel,
}: {
  result: FetcherResult
  /** The pack's; null for a result that's only what was searched for. */
  episodes: FoundEpisode[] | null
  asked: number | null
  owned: Owned | null
  busy: boolean
  onGet: (choice: Choice) => void
  onCancel: () => void
}) {
  const { choices, initial, underWay } = packChoices(episodes ?? [], asked)
  const [key, setKey] = useState(initial)
  const [replace, setReplace] = useState(false)
  const chosen = choices.find((c) => c.key === key)
  const files = episodes ? (chosen?.episodes ?? []).filter((e) => e.has_file) : owned ? [owned] : []
  const better = replace ? betterReplaced(files, result.height) : 0
  const ready = episodes === null || chosen !== undefined
  const name = useId()
  const have = files.length === 1 ? 'the file you have' : `the ${files.length} files you have`
  return (
    <div className={styles.picker}>
      {choices.length > 1 && (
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
      {files.length > 0 && (
        <fieldset className={styles.choices}>
          <legend className={styles.legend}>What to do with {have}</legend>
          <label className={styles.choice}>
            <input
              type="radio"
              name={`${name}-files`}
              checked={!replace}
              onChange={() => setReplace(false)}
            />
            Keep {have}, and play the new {files.length === 1 ? 'one' : 'ones'} first
          </label>
          <label className={styles.choice}>
            <input
              type="radio"
              name={`${name}-files`}
              checked={replace}
              onChange={() => setReplace(true)}
            />
            Delete {have} when the new {files.length === 1 ? 'one is' : 'ones are'} in
          </label>
        </fieldset>
      )}
      {better > 0 && (
        <p className={styles.warning} role="status">
          {files.length === 1
            ? 'The file you’d delete is'
            : `${better} of the files you’d delete ${better === 1 ? 'is' : 'are'}`}{' '}
          better than {resolution(result.height)}.
        </p>
      )}
      <div className={styles.pickerActions}>
        {ready && (
          <button
            type="button"
            className={`${ui.button} ${ui.small} ${ui.primary}`}
            disabled={busy}
            onClick={() =>
              onGet(chosen ? { episodes: picked(chosen.episodes, replace) } : { replace })
            }
          >
            {chosen ? `Get ${plural(chosen.episodes.length, 'episode')}` : 'Get this one'}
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
  owned,
  onGet,
}: {
  result: FetcherResult
  /** The episodes that packs have. */
  known: FoundEpisode[]
  /** The episode Find was on, if it was on one. */
  asked: number | null
  owned: Owned | null
  onGet: (choice: Choice) => Promise<void>
}) {
  const [busy, setBusy] = useState(false)
  const [choosing, setChoosing] = useState(false)
  const { covers } = result
  const inside = new Set(covers?.episodes)
  const episodes = known.filter((e) => inside.has(e.item_id))
  // One missing episode, or a movie without a file, leaves nothing to choose.
  const simple = covers
    ? episodes.length === 1 && !episodes[0].has_file && !episodes[0].in_progress
    : !owned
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
  const get = async (choice: Choice) => {
    setBusy(true)
    await onGet(choice)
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
          aria-expanded={simple ? undefined : choosing}
          disabled={busy}
          onClick={() => {
            if (simple) {
              void get(covers ? { episodes: picked(episodes, false) } : {})
            } else {
              setChoosing(!choosing)
            }
          }}
        >
          {simple ? 'Get' : 'Get…'}
        </button>
      </div>
      {choosing && !simple && (
        <Picker
          result={result}
          episodes={covers ? episodes : null}
          asked={asked}
          owned={owned}
          busy={busy}
          onGet={get}
          onCancel={() => setChoosing(false)}
        />
      )}
    </li>
  )
}

/** How a plugin is doing with something, and a way to stop it or try again. */
function Report({
  label,
  failed,
  report = null,
  cancel,
  onCancel,
  onRetry,
}: {
  label: string
  failed: boolean
  /** Has why it failed. */
  report?: Acquisition | null
  /** The button's text, when it can be stopped. */
  cancel: string | null
  onCancel: () => void
  /** When it can be tried again. */
  onRetry: (() => Promise<void>) | null
}) {
  const [retrying, setRetrying] = useState(false)
  const retry = async (action: () => Promise<void>) => {
    setRetrying(true)
    await action()
    setRetrying(false)
  }
  return (
    <div className={styles.report} role="status">
      <div className={styles.text}>
        <span className={failed ? ui.bad : undefined}>{label}</span>
        <FailureText report={report} />
      </div>
      {cancel && (
        <button type="button" className={ui.textButton} onClick={onCancel}>
          {cancel}
        </button>
      )}
      {onRetry && (
        <button
          type="button"
          className={ui.textButton}
          disabled={retrying}
          onClick={() => retry(onRetry)}
        >
          Retry
        </button>
      )}
    </div>
  )
}

/** One plugin's results, and how it's doing. Searches by itself. */
function Fetcher({
  plugin,
  target,
  owned = null,
  report,
  groups,
  incoming = [],
  onPicked,
}: {
  plugin: Plugin
  target: Target
  owned?: Owned | null
  /** On the episode or movie Find is on. */
  report?: Acquisition
  /** What it's getting of the series Find is on. */
  groups?: AcquisitionGroupCounts[]
  /** The reports in `groups`. */
  incoming?: ItemAcquisition[]
  onPicked?: () => void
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
          report={report}
          failed={report.state === 'failed'}
          cancel={working && canCancel ? (report.group ? 'Cancel this episode' : 'Cancel') : null}
          onCancel={() => attempt(() => api.fetcherCancel(target.itemId, plugin.id))}
          onRetry={
            retrier([plugin], report) &&
            (() => attempt(() => api.fetcherRetry(target.itemId, plugin.id)))
          }
        />
      )}
      {groups?.map((g) => (
        <Report
          key={g.id}
          label={`${g.title}: ${groupLabel(g)}`}
          failed={groupState(g) === 'failed'}
          cancel={groupState(g) === 'progress' && canCancel ? 'Cancel' : null}
          onCancel={() => attempt(() => api.fetcherCancelGroup(plugin.id, g.id))}
          onRetry={
            groupState(g) === 'failed' && groupRetrier([plugin], g, incoming)
              ? () => attempt(() => api.fetcherRetryGroup(plugin.id, g.id))
              : null
          }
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
              owned={owned}
              onGet={(choice) =>
                attempt(async () => {
                  await api.fetcherPick(target, plugin.id, r.id, choice)
                  onPicked?.()
                })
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

export function FindPanel({
  itemId,
  title,
  note,
  onPicked,
  onClose,
}: {
  itemId: number
  title: string
  /** Shown above the results. */
  note?: ReactNode
  onPicked?: () => void
  onClose: () => void
}) {
  const plugins = useApi('plugins', api.plugins)
  const item = useApi(`item:${itemId}`, () => api.item(itemId))
  useLiveEvents(['acquisition.changed', 'link.created'], item.reload)
  const files = item.data?.files.filter((f) => f.status === 'present') ?? []
  const owned =
    files.length > 0
      ? { has_file: true, best_height: Math.max(...files.map((f) => f.height ?? 0)) }
      : null
  return (
    <SidePanel title={`Find ${title}`} onClose={onClose}>
      {note}
      <PluginsError error={plugins.error} />
      {(item.data || item.error) &&
        searchers(plugins.data).map((p) => (
          <Fetcher
            key={p.id}
            plugin={p}
            target={{ itemId }}
            owned={owned}
            report={item.data?.acquisitions.find((a) => a.source === p.source && !a.stale)}
            onPicked={onPicked}
          />
        ))}
    </SidePanel>
  )
}

export function FindEpisodesPanel({
  seriesId,
  episodes,
  title,
  note,
  onPicked,
  onClose,
}: {
  seriesId: number
  episodes: number[]
  title: string
  /** Shown above the results. */
  note?: ReactNode
  onPicked?: () => void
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
      {note}
      <PluginsError error={plugins.error} />
      {packSearchers(plugins.data).map((p) => (
        <Fetcher
          key={p.id}
          plugin={p}
          target={target}
          groups={groupsOf(p.source)}
          incoming={incoming.data?.items}
          onPicked={onPicked}
        />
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
