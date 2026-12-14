import { useEffect, useRef, useState } from 'react'
import type { Library, Root } from '../../api/client'
import { RootSettings } from './RootSettings'
import { namingSource, rootStatus } from './roots'
import styles from './Libraries.module.css'

/** One folder in a list: its path and how it's doing, opening to its settings in place. */
export function RootRow({
  root,
  library,
  startOpen,
  onChanged,
}: {
  root: Root
  library: Library
  /** Linked to, so open and in view from the start. */
  startOpen: boolean
  onChanged: () => Promise<void>
}) {
  const [open, setOpen] = useState(startOpen)
  // Stays mounted once opened, so closing the row keeps unsaved edits.
  const [opened, setOpened] = useState(startOpen)
  const row = useRef<HTMLLIElement>(null)
  useEffect(() => {
    if (startOpen) {
      row.current?.scrollIntoView({ block: 'nearest' })
    }
  }, [startOpen])
  const status = rootStatus(root)
  const panel = `root-settings-${root.id}`
  return (
    <li ref={row}>
      <button
        type="button"
        className={`${styles.rootRow} ${root.online ? '' : styles.offline}`}
        aria-expanded={open}
        aria-controls={opened ? panel : undefined}
        onClick={() => {
          setOpen(!open)
          setOpened(true)
        }}
      >
        <span className={styles.identity}>
          <span className={styles.pathLine}>
            <span className={styles.rowPath}>{root.path}</span>
            {root.id === library.new_items_root_id && (
              <span className={styles.tag}>New items go here</span>
            )}
          </span>
          <span className={`${styles.status} ${styles[status.tone]}`}>
            <span className={styles.dot} aria-hidden="true" />
            {status.text}
          </span>
        </span>
        <span className={styles.muted}>
          {root.read_only ? 'Read-only' : 'Writable'}
          {library.kind !== 'folders' && !root.read_only && ` · ${namingSource(root)}`}
        </span>
        <span className={styles.chevron} aria-hidden="true">
          ›
        </span>
      </button>
      {opened && (
        <div id={panel} role="group" aria-label={`Settings of ${root.path}`} hidden={!open}>
          <RootSettings library={library} root={root} onChanged={onChanged} />
        </div>
      )}
    </li>
  )
}
