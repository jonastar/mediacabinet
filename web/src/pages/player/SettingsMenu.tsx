import { Flag } from './icons'
import styles from './Player.module.css'

const SPEEDS = [0.75, 1, 1.25, 1.5, 2]
const SUBTITLE_STEP_MS = 100

const delayLabel = (ms: number) => `${ms > 0 ? '+' : ''}${ms} ms`

/** Speed, delays, and the playback info and problem report. */
export function SettingsMenu({
  speed,
  onSpeed,
  subtitleDelay,
  onSubtitleDelay,
  canDelaySubtitles,
  info,
  onInfo,
  onReport,
}: {
  speed: number
  onSpeed: (speed: number) => void
  /** In milliseconds; later is positive. */
  subtitleDelay: number
  onSubtitleDelay: (ms: number) => void
  /** Only subtitles drawn over the video can be moved; burned-in ones can't. */
  canDelaySubtitles: boolean
  info: boolean
  onInfo: () => void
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
      <div className={styles.setting}>
        Audio delay
        <span className={styles.stepper} title="Not built yet">
          <button type="button" disabled aria-label="Audio 50 ms earlier">
            −
          </button>
          <output>{delayLabel(0)}</output>
          <button type="button" disabled aria-label="Audio 50 ms later">
            +
          </button>
        </span>
      </div>
      <div className={styles.setting}>
        Subtitle delay
        <span
          className={styles.stepper}
          title={canDelaySubtitles ? undefined : 'Turn on text subtitles to move them'}
        >
          <button
            type="button"
            disabled={!canDelaySubtitles}
            aria-label="Subtitles 100 ms earlier"
            onClick={() => onSubtitleDelay(subtitleDelay - SUBTITLE_STEP_MS)}
          >
            −
          </button>
          <output>{delayLabel(subtitleDelay)}</output>
          <button
            type="button"
            disabled={!canDelaySubtitles}
            aria-label="Subtitles 100 ms later"
            onClick={() => onSubtitleDelay(subtitleDelay + SUBTITLE_STEP_MS)}
          >
            +
          </button>
        </span>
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
        Skip intros &amp; recaps
        <span className={styles.switch} aria-hidden="true" />
      </button>
      <button
        type="button"
        className={styles.setting}
        role="menuitemcheckbox"
        aria-checked={info}
        onClick={onInfo}
      >
        <span>
          Playback info
          <small>Codecs, bitrate, buffer, dropped frames (i)</small>
        </span>
        <span className={styles.switch} aria-hidden="true" />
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
