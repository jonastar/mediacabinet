import { useState } from 'react'
import { api, type LinkedFile, type Version } from '../../api/client'
import { Streams } from '../../components/Streams'
import { audioLabel, codecName } from '../../core/labels'
import { ago, bytes, hdrName, matchSummary } from '../../lib/format'
import { versionName } from './files'
import detail from './Detail.module.css'
import styles from './Versions.module.css'

function chips(f: LinkedFile, version: Version | undefined) {
  const audio = version?.audio[0]
  return [
    f.hdr_format ? hdrName(f.hdr_format) : 'SDR',
    codecName(f.video_codec),
    audio ? audioLabel(audio, 0) : null,
  ].filter((c): c is string => Boolean(c))
}

/** For admins: which of an item's files plays first, and deleting one. */
export function FileActions({
  file,
  files,
  itemId,
  alsoIn = [],
  onChanged,
}: {
  file: LinkedFile
  /** All of the item's, in the order they're ranked in. */
  files: LinkedFile[]
  itemId: number
  /** The other episodes in the file. */
  alsoIn?: string[]
  onChanged: () => void
}) {
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const present = files.filter((f) => f.status === 'present')
  if (file.status !== 'present') {
    return null
  }
  const run = async (action: () => Promise<void>) => {
    setError(null)
    setBusy(true)
    try {
      await action()
      onChanged()
    } catch (e) {
      setError((e as Error).message)
    }
    setBusy(false)
  }
  const remove = () => {
    const warnings = [
      `Delete ${file.relative_path} from the disk, with its subtitles? This can't be undone.`,
      alsoIn.length > 0 &&
        `${alsoIn.join(' and ')} ${alsoIn.length === 1 ? 'is' : 'are'} in it too.`,
      present.length === 1 && "It's the only file there is.",
    ]
    if (window.confirm(warnings.filter(Boolean).join('\n\n'))) {
      void run(() => api.deleteFile(file.file_id))
    }
  }
  return (
    <>
      <div className={styles.actions}>
        {present.length > 1 &&
          (present[0] === file ? (
            <span className={styles.first}>Plays first</span>
          ) : (
            <button
              type="button"
              className={styles.button}
              disabled={busy}
              onClick={() => run(() => api.preferFile(file.file_id, itemId))}
            >
              Play this one first
            </button>
          ))}
        <button type="button" className={styles.button} disabled={busy} onClick={remove}>
          Delete file
        </button>
      </div>
      {error && (
        <p className={styles.error} role="alert">
          {error}
        </p>
      )}
    </>
  )
}

/** An item's files: to choose what to play from, or in Edit mode to look after. */
export function Versions({
  itemId,
  files,
  versions,
  selectedId,
  manage,
  folderVideo = false,
  onSelect,
  onChanged,
}: {
  itemId: number
  /** As `ranked` sorts them. */
  files: LinkedFile[]
  versions: Version[] | null
  selectedId: number | null | undefined
  manage: boolean
  folderVideo?: boolean
  onSelect: (fileId: number) => void
  onChanged: () => void
}) {
  const multiple = files.filter((f) => f.status === 'present').length > 1
  return (
    <section className={detail.featured} aria-labelledby="versions-title">
      <h2 id="versions-title" className={detail.featuredTitle}>
        {folderVideo ? 'File' : manage ? 'Files' : 'Versions'}
      </h2>
      {files.length === 0 && <p className={detail.notice}>No files linked yet.</p>}
      {files.map((f) => {
        const available = f.status === 'present'
        const on = available && f.file_id === selectedId
        const name = folderVideo ? f.relative_path.split('/').pop() : versionName(f)
        const body = (
          <>
            <span className={styles.versionText}>
              <span className={styles.versionName}>{name}</span>
              {available ? (
                <span className={styles.chips}>
                  {chips(
                    f,
                    versions?.find((v) => v.file_id === f.file_id),
                  ).map((c) => (
                    <span key={c} className={styles.chip}>
                      {c}
                    </span>
                  ))}
                </span>
              ) : (
                <span className={styles.gone}>
                  File {f.status} · last seen {ago(f.last_seen)}
                </span>
              )}
              {manage && (
                <span className={styles.path}>
                  {f.root_path}/{f.relative_path} · {matchSummary([f])}
                </span>
              )}
              {manage && <Streams fileId={f.file_id} />}
              {manage && (
                <FileActions file={f} files={files} itemId={itemId} onChanged={onChanged} />
              )}
            </span>
            {available && <span className={styles.size}>{bytes(f.size)}</span>}
          </>
        )
        if (manage || !multiple || !available) {
          return (
            <div key={f.file_id} className={`${styles.version} ${on && !manage ? styles.on : ''}`}>
              {body}
            </div>
          )
        }
        return (
          <label key={f.file_id} className={`${styles.version} ${on ? styles.on : ''}`}>
            <input
              type="radio"
              name="version"
              className={styles.radio}
              checked={on}
              onChange={() => onSelect(f.file_id)}
            />
            {body}
          </label>
        )
      })}
    </section>
  )
}
