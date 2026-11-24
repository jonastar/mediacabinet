import { api, type MissingFile } from '../../api/client'
import { useApi } from '../../api/useApi'
import { Link } from '../../components/Link'
import { Failed, Loading } from '../../components/Status'
import { dayTimeLabel } from '../../lib/format'
import { groupBy } from '../../lib/groupBy'
import { useLiveEvents } from '../../lib/live'
import { episodePath, itemPath } from '../../lib/router'
import { count } from '../libraries/roots'
import { ManageFrame, Pill, SectionCard } from './ui'
import ui from './ui.module.css'

function itemLink(f: MissingFile) {
  if (f.item_id == null) {
    return null
  }
  const to =
    f.series_id != null
      ? episodePath(f.series_id, f.item_id, f.library_id)
      : itemPath('movie', f.item_id, f.library_id)
  return <Link to={to}>{f.series_title ? `${f.series_title} · ${f.title}` : f.title}</Link>
}

/** Files the last scans didn't find, by folder. */
export function MissingPage() {
  const missing = useApi('missing-files', api.missingFiles)
  useLiveEvents(
    ['file.missing', 'file.restored', 'file.removed', 'scan.finished'],
    missing.reload,
    1000,
  )
  if (missing.error) {
    return <Failed error={missing.error} onRetry={missing.reload} />
  }
  if (!missing.data) {
    return <Loading />
  }
  const { files, total } = missing.data
  const byRoot = groupBy(files, (f) => f.root_id)
  return (
    <ManageFrame
      title="Files missing"
      subtitle="Files the last scan didn’t find. Nothing is removed: matches and watch history stay, and a file that comes back picks them up again."
    >
      {total === 0 && <div className={ui.empty}>All files were found on the last scan.</div>}
      {[...byRoot.values()].map((group) => {
        const r = group[0]
        return (
          <SectionCard
            key={r.root_id}
            id={`missing-${r.root_id}`}
            title={r.root_path}
            description={`${r.library_name} · ${count(group.length, 'file')} missing`}
            aside={
              <>
                {r.root_offline && <Pill tone="coral">Folder offline</Pill>}
                <Link
                  to={`/manage/libraries/${r.library_id}/roots/${r.root_id}`}
                  className={`${ui.button} ${ui.small}`}
                >
                  Open folder
                </Link>
              </>
            }
          >
            <ul className={ui.rows}>
              {group.map((f) => (
                <li key={f.file_id} className={ui.listRow}>
                  <span className={ui.grow}>
                    <span className={ui.mono}>{f.path}</span>
                    <span className={ui.muted}>{itemLink(f) ?? 'Not matched to anything'}</span>
                  </span>
                  <span className={ui.muted}>Last seen {dayTimeLabel(f.last_seen)}</span>
                </li>
              ))}
            </ul>
          </SectionCard>
        )
      })}
      {total > files.length && (
        <p className={ui.muted}>And {count(total - files.length, 'file')} more.</p>
      )}
    </ManageFrame>
  )
}
