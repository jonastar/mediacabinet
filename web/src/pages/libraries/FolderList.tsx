import type { Library } from '../../api/client'
import { AddFolder } from './AddFolder'
import { RootRow } from './RootRow'
import styles from './Libraries.module.css'

/**
 * A library's folders, each opening to its settings, with adding one at the
 * end. The same in Manage and in the first-run setup.
 */
export function FolderList({
  library,
  openRoot,
  adding,
  onAdding,
  onChanged,
}: {
  library: Library
  /** A folder linked to, open from the start. */
  openRoot?: number
  adding: boolean
  onAdding: (adding: boolean) => void
  onChanged: () => Promise<void>
}) {
  return (
    <div className={styles.folderList}>
      {library.roots.length > 0 && (
        <ul className={styles.rootList} aria-label={`Folders in ${library.name}`}>
          {library.roots.map((r) => (
            <RootRow
              key={r.id}
              root={r}
              library={library}
              startOpen={r.id === openRoot}
              onChanged={onChanged}
            />
          ))}
        </ul>
      )}
      {adding ? (
        <AddFolder
          library={library}
          onAdded={() => {
            onAdding(false)
            onChanged()
          }}
          onCancel={() => onAdding(false)}
        />
      ) : (
        <button type="button" className={styles.addRow} onClick={() => onAdding(true)}>
          <span aria-hidden="true">+</span>
          {library.roots.length ? 'Add another folder' : 'Add a folder'}
        </button>
      )}
    </div>
  )
}
