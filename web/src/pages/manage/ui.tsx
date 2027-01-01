import { type ReactNode, useEffect, useId, useRef, useState } from 'react'
import { BackIcon } from '../../components/Icons'
import { Link } from '../../components/Link'
import styles from './ui.module.css'

/** A Manage page: its title, a line under it, its actions, then its content. */
export function ManageFrame({
  title,
  subtitle,
  actions,
  back,
  pathTitle = false,
  children,
}: {
  title: string
  subtitle?: ReactNode
  actions?: ReactNode
  back?: { to: string; label: string }
  /** The title is a path on disk. */
  pathTitle?: boolean
  children: ReactNode
}) {
  return (
    <div className={styles.page}>
      <div className={styles.inner}>
        {back && (
          <Link to={back.to} className={styles.crumb}>
            <BackIcon />
            {back.label}
          </Link>
        )}
        <div className={styles.header}>
          <div className={styles.heading}>
            <h1 className={pathTitle ? styles.pathTitle : undefined}>{title}</h1>
            {subtitle && <div className={styles.subtitle}>{subtitle}</div>}
          </div>
          {actions && <div className={styles.row}>{actions}</div>}
        </div>
        {children}
      </div>
    </div>
  )
}

export function SubTabs({
  label,
  tabs,
  current,
}: {
  label: string
  /** `alert` says what's wrong there, and shows as a dot. */
  tabs: { id: string; label: string; to: string; count?: number; alert?: string }[]
  current: string
}) {
  return (
    <nav aria-label={label} className={styles.tabs}>
      {tabs.map((t) => (
        <Link
          key={t.id}
          to={t.to}
          className={styles.tab}
          aria-current={t.id === current ? 'page' : undefined}
        >
          {t.label}
          {t.count ? ` · ${t.count}` : ''}
          {t.alert && (
            <span role="img" aria-label={t.alert} title={t.alert} className={styles.tabAlert} />
          )}
        </Link>
      ))}
    </nav>
  )
}

/** A card of settings or a list, with what it's for and its own actions. */
export function SectionCard({
  id,
  title,
  description,
  aside,
  footer,
  children,
}: {
  id: string
  title: string
  description?: ReactNode
  /** Beside the title: a pill or a button. */
  aside?: ReactNode
  footer?: ReactNode
  children?: ReactNode
}) {
  return (
    <section id={id} aria-labelledby={`${id}-title`} className={styles.card}>
      <div className={styles.cardHead}>
        <div className={styles.cardTitle}>
          <h2 id={`${id}-title`}>{title}</h2>
          {description && <p className={styles.muted}>{description}</p>}
        </div>
        {aside && <div className={styles.row}>{aside}</div>}
      </div>
      {children}
      {footer && <div className={styles.cardFooter}>{footer}</div>}
    </section>
  )
}

export type Tone = 'grey' | 'teal' | 'amber' | 'coral' | 'green' | 'blue'

export function Pill({
  tone = 'grey',
  title,
  children,
}: {
  tone?: Tone
  title?: string
  children: ReactNode
}) {
  return (
    <span
      className={`${styles.pill} ${tone === 'grey' ? '' : styles[`pill_${tone}`]}`}
      title={title}
    >
      {children}
    </span>
  )
}

export interface MenuAction {
  label: string
  to?: string
  onClick?: () => void
  disabled?: boolean
  title?: string
  danger?: boolean
}

/** A button that opens a list of less common actions. */
export function ActionMenu({
  label,
  name,
  actions,
  small = false,
  start = false,
  disabled = false,
}: {
  label: ReactNode
  /** Spoken, when the label is only a symbol. */
  name?: string
  actions: MenuAction[]
  small?: boolean
  /** Opens along the button's start edge. */
  start?: boolean
  disabled?: boolean
}) {
  const [open, setOpen] = useState(false)
  const wrap = useRef<HTMLDivElement>(null)
  const button = useRef<HTMLButtonElement>(null)

  useEffect(() => {
    if (!open) {
      return
    }
    wrap.current?.querySelector<HTMLElement>('[role=menuitem]:not(:disabled)')?.focus()
    const outside = (e: PointerEvent) => {
      if (!wrap.current?.contains(e.target as Node)) {
        setOpen(false)
      }
    }
    document.addEventListener('pointerdown', outside)
    return () => document.removeEventListener('pointerdown', outside)
  }, [open])

  const move = (step: number) => {
    const items = [
      ...(wrap.current?.querySelectorAll<HTMLElement>('[role=menuitem]:not(:disabled)') ?? []),
    ]
    const at = items.indexOf(document.activeElement as HTMLElement)
    items[(at + step + items.length) % items.length]?.focus()
  }

  return (
    <div
      ref={wrap}
      className={styles.menuWrap}
      onKeyDown={(e) => {
        if (!open) {
          return
        }
        if (e.key === 'Escape') {
          setOpen(false)
          button.current?.focus()
        } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
          e.preventDefault()
          move(e.key === 'ArrowDown' ? 1 : -1)
        } else if (e.key === 'Tab') {
          setOpen(false)
        }
      }}
    >
      <button
        ref={button}
        type="button"
        className={`${styles.button} ${small ? styles.small : ''}`}
        aria-label={name}
        aria-haspopup="menu"
        aria-expanded={open}
        disabled={disabled}
        onClick={() => setOpen(!open)}
      >
        {label}
      </button>
      {open && (
        <div role="menu" className={`${styles.menu} ${start ? styles.menuStart : ''}`}>
          {actions.map((a) =>
            a.to && !a.disabled ? (
              <Link
                key={a.label}
                to={a.to}
                role="menuitem"
                className={styles.menuItem}
                title={a.title}
                onClick={() => setOpen(false)}
              >
                {a.label}
              </Link>
            ) : (
              <button
                key={a.label}
                type="button"
                role="menuitem"
                className={`${styles.menuItem} ${a.danger ? styles.danger : ''}`}
                disabled={a.disabled}
                title={a.title}
                onClick={() => {
                  setOpen(false)
                  button.current?.focus()
                  a.onClick?.()
                }}
              >
                {a.label}
              </button>
            ),
          )}
        </div>
      )}
    </div>
  )
}

/**
 * A form in a drawer at the right edge. Closes with Escape, × or a click beside it.
 * Starts on the field with `data-autofocus`, if any.
 */
export function SidePanel({
  title,
  onClose,
  children,
}: {
  title: string
  onClose: () => void
  children: ReactNode
}) {
  const id = useId()
  const dialog = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    const el = dialog.current
    if (el && !el.open) {
      el.showModal()
      // showModal focuses the close button, and autoFocus runs before there's anything to focus.
      el.querySelector<HTMLElement>('[data-autofocus]')?.focus()
    }
  }, [])
  return (
    <dialog
      ref={dialog}
      className={styles.panel}
      aria-labelledby={id}
      onCancel={(e) => {
        // A cancelled file picker inside bubbles here too.
        if (e.target === dialog.current) {
          e.preventDefault()
          onClose()
        }
      }}
      onClick={(e) => {
        if (e.target === dialog.current) {
          onClose()
        }
      }}
    >
      <div className={styles.panelHead}>
        <h2 id={id}>{title}</h2>
        <button type="button" className={styles.close} aria-label="Close" onClick={onClose}>
          ×
        </button>
      </div>
      <div className={styles.panelBody}>{children}</div>
    </dialog>
  )
}

/** Copies `text`, saying so for a moment. Not there without a clipboard. */
export function CopyButton({
  text,
  className = `${styles.button} ${styles.small}`,
}: {
  text: string
  className?: string
}) {
  const [copied, setCopied] = useState(false)
  // Browsers only offer the clipboard over HTTPS or on localhost.
  if (!window.isSecureContext) {
    return null
  }
  const copy = async () => {
    await navigator.clipboard.writeText(text)
    setCopied(true)
    window.setTimeout(() => setCopied(false), 1500)
  }
  return (
    <button type="button" className={className} onClick={copy}>
      {copied ? 'Copied' : 'Copy'}
    </button>
  )
}

export function CopyField({ value }: { value: string }) {
  return (
    <div className={styles.copy}>
      <code>{value}</code>
      <CopyButton text={value} />
    </div>
  )
}

export function FilterChips<T extends string>({
  label,
  options,
  value,
  onChange,
}: {
  label: string
  options: { value: T; label: string; count?: number }[]
  value: T
  onChange: (value: T) => void
}) {
  return (
    <div role="group" aria-label={label} className={styles.chips}>
      {options.map((o) => (
        <button
          key={o.value}
          type="button"
          className={styles.chip}
          aria-pressed={o.value === value}
          onClick={() => onChange(o.value)}
        >
          {o.label}
          {o.count ? ` ${o.count}` : ''}
        </button>
      ))}
    </div>
  )
}

/** Says a page shows what's coming, with examples rather than real data. */
export function PlaceholderNotice({ children }: { children: ReactNode }) {
  return (
    <div className={styles.placeholder} role="note">
      <b>Not built yet</b>
      <span>{children}</span>
    </div>
  )
}
