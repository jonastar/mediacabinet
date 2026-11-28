import { useEffect, useRef, useState } from 'react'
import { signOut, useUser } from '../lib/session'
import { ChevronDownIcon, RemoteIcon, SignOutIcon, UserIcon } from './Icons'
import { Link } from './Link'
import styles from './Shell.module.css'

/** Who you are, opening a menu upwards: your account, TV mode and signing out. At the foot
    of a sidebar. */
export function UserMenu({ path }: { path: string }) {
  const user = useUser()
  const [open, setOpen] = useState(false)
  const wrap = useRef<HTMLDivElement>(null)
  const button = useRef<HTMLButtonElement>(null)
  const name = user.is_guest ? 'Guest' : user.name

  useEffect(() => {
    if (!open) {
      return
    }
    wrap.current?.querySelector<HTMLElement>('[role=menuitem]')?.focus()
    const outside = (e: PointerEvent) => {
      if (!wrap.current?.contains(e.target as Node)) {
        setOpen(false)
      }
    }
    document.addEventListener('pointerdown', outside)
    return () => document.removeEventListener('pointerdown', outside)
  }, [open])

  const move = (step: number) => {
    const items = [...(wrap.current?.querySelectorAll<HTMLElement>('[role=menuitem]') ?? [])]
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
      {open && (
        <div role="menu" aria-label={name} className={styles.userMenu}>
          <Link
            to="/account"
            role="menuitem"
            className={styles.userItem}
            aria-current={path === '/account' ? 'page' : undefined}
            onClick={() => setOpen(false)}
          >
            <UserIcon />
            Account
          </Link>
          {/* The TV app, served beside this one: a page load, not a route here. */}
          <a
            href="/tv-mode/"
            role="menuitem"
            className={styles.userItem}
            title="Browse and watch with a remote or arrow keys"
          >
            <RemoteIcon />
            TV mode
          </a>
          <div className={styles.userDivider} />
          <button
            type="button"
            role="menuitem"
            className={styles.userItem}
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
      <button
        ref={button}
        type="button"
        className={styles.who}
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
      >
        <span className={styles.avatar} aria-hidden="true">
          {name.slice(0, 1).toUpperCase()}
        </span>
        <span className={styles.identity}>
          <span className={styles.name}>{name}</span>
          <span className={styles.role}>
            {user.is_admin ? 'Admin' : user.is_guest ? 'Trying it out' : 'Account'}
          </span>
        </span>
        <span className={styles.chevron}>
          <ChevronDownIcon />
        </span>
      </button>
    </div>
  )
}
