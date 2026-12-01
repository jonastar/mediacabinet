import { useEffect, useRef, useState } from 'react'
import { api } from '../api/client'
import { signedIn, signOut, useUser } from '../lib/session'
import { ChevronDownIcon, IncognitoIcon, RemoteIcon, SignOutIcon, UserIcon } from './Icons'
import { Link } from './Link'
import styles from './UserMenu.module.css'

/** Who you are, at the end of the top bar, opening a menu with your account, incognito,
    TV mode and signing out. */
export function UserMenu({ path }: { path: string }) {
  const user = useUser()
  const [open, setOpen] = useState(false)
  const wrap = useRef<HTMLDivElement>(null)
  const button = useRef<HTMLButtonElement>(null)
  const name = user.is_guest ? 'Guest' : user.name
  const role = user.is_admin ? 'Admin' : user.is_guest ? 'Trying it out' : 'Account'

  useEffect(() => {
    if (!open) {
      return
    }
    wrap.current?.querySelector<HTMLElement>('[role^=menuitem]')?.focus()
    const outside = (e: PointerEvent) => {
      if (!wrap.current?.contains(e.target as Node)) {
        setOpen(false)
      }
    }
    document.addEventListener('pointerdown', outside)
    return () => document.removeEventListener('pointerdown', outside)
  }, [open])

  const [saving, setSaving] = useState(false)
  const toggleIncognito = async () => {
    if (saving) {
      return
    }
    setSaving(true)
    try {
      signedIn(await api.updateMe({ incognito: !user.incognito }))
    } catch (err) {
      window.alert(`Couldn't change incognito: ${(err as Error).message}`)
    } finally {
      setSaving(false)
    }
  }

  const move = (step: number) => {
    const items = [...(wrap.current?.querySelectorAll<HTMLElement>('[role^=menuitem]') ?? [])]
    const at = items.indexOf(document.activeElement as HTMLElement)
    items[(at + step + items.length) % items.length]?.focus()
  }

  return (
    <div
      ref={wrap}
      className={styles.user}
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
        className={styles.who}
        aria-label={user.incognito ? `${name}, incognito` : name}
        aria-haspopup="menu"
        aria-expanded={open}
        title={user.incognito ? `${name} · Incognito` : name}
        onClick={() => setOpen(!open)}
      >
        <span className={styles.avatar} aria-hidden="true">
          {name.slice(0, 1).toUpperCase()}
          {user.incognito && (
            <span className={styles.incognitoMark}>
              <IncognitoIcon />
            </span>
          )}
        </span>
        <span className={styles.chevron}>
          <ChevronDownIcon />
        </span>
      </button>
      {open && (
        <div role="menu" aria-label={name} className={styles.menu}>
          <div className={styles.identity}>
            <span className={`${styles.avatar} ${styles.large}`} aria-hidden="true">
              {name.slice(0, 1).toUpperCase()}
            </span>
            <span className={styles.names}>
              <span className={styles.name}>{name}</span>
              <span className={styles.role}>{role}</span>
            </span>
          </div>
          <div className={styles.divider} />
          <Link
            to="/account"
            role="menuitem"
            className={styles.item}
            aria-current={path === '/account' ? 'page' : undefined}
            onClick={() => setOpen(false)}
          >
            <UserIcon />
            Account
          </Link>
          {/* Stays open, so the switch is seen to change. */}
          <button
            type="button"
            role="menuitemcheckbox"
            aria-checked={user.incognito}
            className={styles.item}
            aria-busy={saving}
            title="Hides what you watch from other users from now on. Admins still see it."
            onClick={toggleIncognito}
          >
            <IncognitoIcon />
            Incognito
            <span className={styles.switch} aria-hidden="true" />
          </button>
          {/* The TV app, served beside this one: a page load, not a route here. */}
          <a
            href="/tv-mode/"
            role="menuitem"
            className={styles.item}
            title="Browse and watch with a remote or arrow keys"
          >
            <RemoteIcon />
            TV mode
          </a>
          <div className={styles.divider} />
          <button
            type="button"
            role="menuitem"
            className={styles.item}
            onClick={() => {
              setOpen(false)
              if (
                !user.is_guest ||
                window.confirm('Sign out? As a guest, what you watched and saved is forgotten.')
              ) {
                signOut()
              }
            }}
          >
            <SignOutIcon />
            Sign out
          </button>
        </div>
      )}
    </div>
  )
}
