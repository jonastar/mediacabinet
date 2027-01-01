import type { ReactNode } from 'react'
import { CopyField, SidePanel } from './ui'
import ui from './ui.module.css'

/** A secret shown once, with what else is needed beside it. Closing it any way but Done asks first. */
export function SecretPanel({
  title,
  label,
  value,
  onDone,
  children,
}: {
  title: string
  /** What it is, e.g. Token. */
  label: string
  value: string
  onDone: () => void
  children?: ReactNode
}) {
  return (
    <SidePanel
      title={title}
      onClose={() => {
        if (window.confirm(`Close this? The ${label.toLowerCase()} won’t be shown again.`)) {
          onDone()
        }
      }}
    >
      <div className={ui.field} role="status">
        {label}
        <CopyField value={value} />
        <p className={ui.hint}>Copy it now: it won’t be shown again.</p>
      </div>
      {children}
      <div className={ui.cardFooter}>
        <button type="button" className={`${ui.button} ${ui.primary}`} onClick={onDone}>
          Done
        </button>
      </div>
    </SidePanel>
  )
}
