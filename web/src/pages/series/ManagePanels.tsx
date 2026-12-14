import { useState } from 'react'
import { api, type MonitorMode, type SeriesDetail } from '../../api/client'
import { ago } from '../../lib/format'
import { provider } from '../detail/metadata'
import { LocationActions } from './LocationActions'
import styles from './ManagePanels.module.css'

interface Props {
  series: SeriesDetail
  /** Reload after a change here. */
  onChanged: () => Promise<unknown>
  onNewPlaylist: () => void
}

/** Monitoring, Metadata, Orderings and Location: Manage mode only. */
export function ManagePanels({ series, onChanged, onNewPlaylist }: Props) {
  const [error, setError] = useState<string | null>(null)
  const primary = series.external_ids.find((x) => x.is_primary)
  const others = [
    ...new Set(series.external_ids.filter((x) => !x.is_primary).map((x) => provider(x.provider))),
  ]

  const act = async (action: () => Promise<unknown>) => {
    setError(null)
    try {
      await action()
      await onChanged()
    } catch (e) {
      setError((e as Error).message)
    }
  }

  return (
    <div className={styles.panels}>
      <section aria-labelledby="p-mon" className={styles.panel}>
        <h2 id="p-mon">Monitoring</h2>
        <label className={styles.field}>
          Monitor
          <select
            value={series.monitor_mode}
            onChange={(e) =>
              act(() => api.setMonitoring(series.id, { mode: e.target.value as MonitorMode }))
            }
          >
            <option value="none">Nothing</option>
            <option value="all">All episodes</option>
            <option value="future">Episodes yet to air</option>
          </select>
          <span className={styles.note}>
            Changing this resets every episode's checkbox. Specials are left out.
          </span>
        </label>
        <label className={styles.field}>
          Quality profile
          <select
            value={series.quality_profile_id ?? ''}
            onChange={(e) =>
              act(() =>
                api.setMonitoring(series.id, {
                  quality_profile_id: e.target.value ? Number(e.target.value) : null,
                }),
              )
            }
          >
            <option value="">None: any file will do</option>
            {series.quality_profiles.map((q) => (
              <option key={q.id} value={q.id}>
                {q.name}
              </option>
            ))}
          </select>
        </label>
        <label className={styles.field}>
          Wanted follows
          <select
            value={series.wanted_follows ?? ''}
            onChange={(e) =>
              act(() => api.setMonitoring(series.id, { wanted_follows: e.target.value || null }))
            }
          >
            <option value="">All episodes</option>
            {series.views
              .filter((v) => v.kind === 'playlist')
              .map((v) => (
                <option key={v.id} value={v.id}>
                  {v.name} playlist
                </option>
              ))}
          </select>
        </label>
      </section>

      <section aria-labelledby="p-meta" className={styles.panel}>
        <h2 id="p-meta">Metadata</h2>
        {primary ? (
          <span className={styles.line}>
            Primary: <b>{provider(primary.provider)}</b>{' '}
            <span className={styles.id}>
              {primary.provider}:{primary.value}
            </span>
          </span>
        ) : (
          <span className={styles.muted}>Not matched to a provider</span>
        )}
        {others.length > 0 && (
          <span className={styles.muted}>Also linked: {others.join(', ')}</span>
        )}
        {series.refresh_error ? (
          <span className={styles.warning}>Last refresh failed: {series.refresh_error}</span>
        ) : (
          series.refreshed_at && (
            <span className={styles.muted}>Refreshed {ago(series.refreshed_at)}</span>
          )
        )}
      </section>

      <section aria-labelledby="p-ord" className={styles.panel}>
        <h2 id="p-ord">Orderings</h2>
        {series.views.map((v) => {
          const matching = series.match_view === v.id || (!series.match_view && v.is_default)
          return (
            <div key={v.id} className={styles.ordering}>
              <span className={styles.spread}>
                <span>
                  {v.name} · {v.kind === 'playlist' ? 'playlist' : provider(v.source)}
                </span>
                {v.is_default ? (
                  <span className={styles.default}>Default</span>
                ) : (
                  v.kind === 'playlist' && (
                    <span className={styles.note}>{v.shared ? 'Shared' : 'Yours'}</span>
                  )
                )}
              </span>
              {v.kind !== 'playlist' &&
                (matching ? (
                  <span className={styles.note}>Used for file matching</span>
                ) : (
                  <button
                    type="button"
                    className={styles.link}
                    onClick={() =>
                      act(() => api.setMatchOrdering(series.id, v.is_default ? null : v.id))
                    }
                  >
                    Use for file matching
                  </button>
                ))}
            </div>
          )
        })}
        <button type="button" className={styles.button} onClick={onNewPlaylist}>
          New playlist…
        </button>
      </section>

      <section aria-labelledby="p-loc" className={styles.panel}>
        <h2 id="p-loc">Location</h2>
        {series.locations.length === 0 && <span className={styles.muted}>No folder yet</span>}
        {series.locations.map((l) => (
          <div key={`${l.root_id}:${l.path}`} className={styles.location}>
            <span className={`${styles.mono} ${l.online ? '' : styles.offline}`}>
              {`${l.root_path.replace(/\/$/, '')}/${l.path}`}
            </span>
            <span className={styles.muted}>
              {[
                l.is_primary ? 'Primary' : null,
                l.online ? (l.write_policy === 'read_only' ? 'Read-only folder' : null) : 'Offline',
                l.online && !l.is_primary
                  ? null
                  : `${l.file_count} ${l.file_count === 1 ? 'file' : 'files'}`,
              ]
                .filter(Boolean)
                .join(' · ')}
            </span>
            {l.corrected_path && (
              <>
                <span className={styles.warning}>
                  The IDs in the folder name aren&apos;t this series&apos;. Rename it to{' '}
                  <span className={styles.mono}>{l.corrected_path.split('/').pop()}</span>?
                </span>
                <button
                  type="button"
                  className={styles.button}
                  disabled={!l.online || l.write_policy === 'read_only'}
                  title={
                    !l.online
                      ? 'The root is offline'
                      : l.write_policy === 'read_only'
                        ? 'The folder is read-only. Make it writable in its settings to rename it.'
                        : undefined
                  }
                  onClick={() => act(() => api.fixFolderIds(series.id, l.root_id))}
                >
                  Rename folder
                </button>
              </>
            )}
          </div>
        ))}
        <LocationActions series={series} onDone={onChanged} />
      </section>
      {error && (
        <p className={`${styles.warning} ${styles.fullWidth}`} role="alert">
          {error}
        </p>
      )}
    </div>
  )
}
