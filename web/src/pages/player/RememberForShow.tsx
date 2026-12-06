import { NotBuilt } from './NotBuilt'
import styles from './Player.module.css'

/** Keeps the picks for the rest of a show. Not built yet. */
export function RememberForShow() {
  return (
    <button
      type="button"
      className={styles.remember}
      role="menuitemcheckbox"
      aria-checked={false}
      disabled
      title="Not built yet"
    >
      <span className={styles.checkbox} aria-hidden="true" />
      Remember for this show
      <NotBuilt />
    </button>
  )
}
