import { useLibraryList } from '../api/shared'
import { useState } from 'react'
import { api } from '../api/client'
import { useApi } from '../api/useApi'
import { Failed, Loading } from '../components/Status'
import { Detail } from './review/Detail'
import { entries, type Entry } from './review/entries'
import { GroupDetail } from './review/GroupDetail'
import { InboxDetail } from './review/InboxDetail'
import { Ignored } from './review/Ignored'
import { useLiveEvents } from '../lib/live'
import { announce, REVIEW_CHANGED_EVENT } from './manage/events'
import { ManageFrame } from './manage/ui'
import ui from './manage/ui.module.css'
import styles from './review/Review.module.css'

function EntryButton({
  entry,
  current,
  expanded,
  onSelect,
}: {
  entry: Entry
  current: Entry
  expanded?: boolean
  onSelect: (key: string) => void
}) {
  return (
    <button
      type="button"
      className={`${ui.splitRow} ${entry.kind === 'group' ? styles.entryGroup : ''}`}
      aria-current={entry.key === current.key}
      aria-expanded={expanded}
      onClick={() => onSelect(entry.key)}
    >
      <span className={styles.entryReason}>{entry.chip}</span>
      <span className={entry.kind === 'group' ? styles.groupName : styles.entryName}>
        {entry.label}
      </span>
    </button>
  )
}

export function ReviewPage() {
  const queue = useApi('review', api.review)
  const ignored = useApi('review-ignored', api.ignoredFolders)
  useLiveEvents(['match.needs_review', 'scan.finished'], queue.reload, 1000)
  const [selected, setSelected] = useState<string | null>(null)
  const [collapsed, setCollapsed] = useState<string | null>(null)
  const libraries = useLibraryList()
  const [library, setLibrary] = useState(0)

  if (queue.error) {
    return <Failed error={queue.error} onRetry={queue.reload} />
  }
  if (!queue.data) {
    return <Loading />
  }
  const roots = libraries.data?.find((l) => l.id === library)?.roots.map((r) => r.id)
  const within = <T extends { root_id: number }>(items: T[]) =>
    roots ? items.filter((x) => roots.includes(x.root_id)) : items
  const list = entries({
    folders: within(queue.data.folders),
    files: within(queue.data.files),
    unmatched: within(queue.data.unmatched),
    inbox: queue.data.inbox.filter((f) => !library || f.library_id === library),
  })
  const current = list.find((e) => e.key === selected) ?? list[0]
  const refresh = () => {
    queue.reload()
    ignored.reload()
    announce(REVIEW_CHANGED_EVENT)
  }
  // A series' files show while it or one of them is selected, and it stays
  // selected after deciding one of them.
  const group = current && ('group' in current && current.group ? current.group : current.key)
  const done = () => {
    // Deciding moves on to the next entry, or to the last when there's none after it.
    const at = list.findIndex((e) => e.key === current?.key)
    const next = list[at + 1] ?? list[at - 1]
    setSelected(group?.startsWith('group:') ? group : (next?.key ?? null))
    refresh()
  }
  // Clicking the selected series again folds its files away, and back.
  const select = (key: string) => {
    if (key === current?.key && current.kind === 'group') {
      setCollapsed(collapsed === key ? null : key)
    } else {
      setCollapsed(null)
    }
    setSelected(key)
  }

  return (
    <ManageFrame
      title="Review queue"
      subtitle="Matches the matcher wasn’t sure about. Nothing uncertain goes in until you decide."
      actions={
        <label className={`${ui.row} ${ui.muted}`}>
          Library
          <select
            className={ui.select}
            value={library}
            onChange={(e) => {
              setLibrary(Number(e.target.value))
              setSelected(null)
            }}
          >
            <option value={0}>All libraries</option>
            {libraries.data
              ?.filter((l) => l.kind !== 'folders')
              .map((l) => (
                <option key={l.id} value={l.id}>
                  {l.name}
                </option>
              ))}
          </select>
        </label>
      }
    >
      {list.length === 0 ? (
        <div className={ui.empty}>
          {library ? 'Nothing to review in this library. ' : 'Nothing to review. '}Every file is
          matched, ignored or waiting for a scan.
        </div>
      ) : (
        <div className={ui.split}>
          <ul aria-label="To review" className={ui.splitList}>
            {list
              .filter((e) => !('group' in e && e.group))
              .map((e) => (
                <li key={e.key}>
                  <EntryButton
                    entry={e}
                    current={current}
                    expanded={
                      e.kind === 'group' ? group === e.key && collapsed !== e.key : undefined
                    }
                    onSelect={select}
                  />
                  {e.kind === 'group' && group === e.key && collapsed !== e.key && (
                    <ul aria-label={`${e.label} files`} className={styles.children}>
                      {list
                        .filter((c) => 'group' in c && c.group === e.key)
                        .map((c) => (
                          <li key={c.key}>
                            <EntryButton entry={c} current={current} onSelect={select} />
                          </li>
                        ))}
                    </ul>
                  )}
                </li>
              ))}
          </ul>
          {/* Keyed so each entry starts with its own selection and picker state. */}
          {current.kind === 'group' ? (
            <GroupDetail
              key={current.key}
              title={current.label}
              files={current.files}
              onSelect={(id) => select(`file:${id}`)}
              onDone={done}
            />
          ) : current.kind === 'inbox' ? (
            <InboxDetail key={current.key} file={current.inbox} onDone={done} />
          ) : (
            <Detail key={current.key} entry={current} onDone={done} />
          )}
        </div>
      )}
      {ignored.data && ignored.data.length > 0 && (
        <Ignored folders={ignored.data} onDone={refresh} />
      )}
    </ManageFrame>
  )
}
