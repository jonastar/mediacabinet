import styles from './Player.module.css'

/** Marks a control that is shown but does nothing yet. */
export function NotBuilt() {
  return <span className={styles.notBuilt}>Not built yet</span>
}
