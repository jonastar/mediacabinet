import type { Motd } from '../api/client'
import { LOCALE } from '../core/locale'
import { useMotd } from '../lib/motd'
import styles from './MotdBanner.module.css'

const thisYear = new Intl.DateTimeFormat(LOCALE, { month: 'short', day: 'numeric' })
const otherYear = new Intl.DateTimeFormat(LOCALE, {
  month: 'short',
  day: 'numeric',
  year: 'numeric',
})

/** When the message was written, as `Nov 28`, with the year if it isn't this one. */
function changedOn(seconds: number) {
  const date = new Date(seconds * 1000)
  const format = date.getFullYear() === new Date().getFullYear() ? thisYear : otherYear
  return format.format(date)
}

const LINK = /(https?:\/\/[^\s<>]+[^\s<>.,;:!?'")\]])/g

/** The message as text, with web addresses as links. */
export function MotdText({ message }: { message: string }) {
  return (
    <>
      {message.split(LINK).map((part, i) =>
        i % 2 === 1 ? (
          <a key={i} href={part} target="_blank" rel="noreferrer">
            {part}
          </a>
        ) : (
          part
        ),
      )}
    </>
  )
}

/** The banner as it looks, for the page and for the preview in Manage → General. */
export function MotdStrip({ motd, onDismiss }: { motd: Motd; onDismiss?: () => void }) {
  return (
    <div
      className={`${styles.banner} ${motd.tone === 'warning' ? styles.warning : styles.info}`}
      role={motd.tone === 'warning' ? 'alert' : 'status'}
    >
      <p className={styles.message}>
        <time className={styles.date} dateTime={new Date(motd.changed_at * 1000).toISOString()}>
          {changedOn(motd.changed_at)}
        </time>
        <MotdText message={motd.message} />
      </p>
      {onDismiss && (
        <button type="button" className={styles.close} aria-label="Dismiss" onClick={onDismiss}>
          ×
        </button>
      )}
    </div>
  )
}

/** The server's message of the day, at the top of every page until dismissed. */
export function MotdBanner() {
  const { motd, dismiss } = useMotd()
  return motd ? <MotdStrip motd={motd} onDismiss={dismiss} /> : null
}
