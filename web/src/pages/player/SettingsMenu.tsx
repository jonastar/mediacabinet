import { ChevronRight, Flag } from './icons'
import styles from './Player.module.css'

const SPEEDS = [0.75, 1, 1.25, 1.5, 2]

/** Speed, and the playback info and problem report. */
export function SettingsMenu({
  speed,
  onSpeed,
  info,
  onInfo,
  onShortcuts,
  onReport,
}: {
  speed: number
  onSpeed: (speed: number) => void
  info: boolean
  onInfo: () => void
  onShortcuts: () => void
  onReport: () => void
}) {
  return (
    <div className={`${styles.menu} ${styles.menuSettings}`} role="menu" aria-label="Settings">
      <div className={styles.setting}>Playback speed</div>
      <div className={styles.speeds} role="group" aria-label="Playback speed">
        {SPEEDS.map((x) => (
          <button key={x} type="button" aria-pressed={x === speed} onClick={() => onSpeed(x)}>
            {x}×
          </button>
        ))}
      </div>
      <div className={styles.sep} />
      <button
        type="button"
        className={styles.setting}
        role="menuitemcheckbox"
        aria-checked={false}
        disabled
        title="Not built yet"
      >
        <span>Skip intros &amp; recaps</span>
        <span className={styles.switch} aria-hidden="true" />
      </button>
      <button
        type="button"
        className={styles.setting}
        role="menuitemcheckbox"
        aria-checked={info}
        onClick={onInfo}
      >
        <span>Playback info</span>
        <span className={styles.switch} aria-hidden="true" />
      </button>
      <button type="button" className={styles.setting} role="menuitem" onClick={onShortcuts}>
        <span>Keyboard shortcuts</span>
        <ChevronRight />
      </button>
      <button
        type="button"
        className={`${styles.setting} ${styles.settingStart}`}
        role="menuitem"
        onClick={onReport}
      >
        <Flag />
        Report a playback problem
      </button>
    </div>
  )
}
