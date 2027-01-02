import type { PlayChoice, PlayPlan } from '../../api/client'
import { Option } from './Option'
import { RememberForTitle } from './RememberForTitle'
import { NO_SUBTITLES } from '../../core/tracks'
import { subtitleDetail, subtitleName } from '../../core/trackLabels'
import styles from './Player.module.css'

const DELAY_STEP_MS = 100

const delayLabel = (ms: number) => `${ms > 0 ? '+' : ''}${ms} ms`

/** The subtitle tracks, and moving the one shown earlier or later. */
export function SubtitlesMenu({
  plan,
  choice,
  onChange,
  forTitle,
  onForTitle,
  delay,
  onDelay,
  canDelay,
}: {
  plan: PlayPlan
  choice: PlayChoice
  onChange: (next: PlayChoice) => void
  /** Picks are remembered for this show or movie, not for its library. */
  forTitle: boolean
  onForTitle: (on: boolean) => void
  /** In milliseconds; later is positive. */
  delay: number
  onDelay: (ms: number) => void
  /** Only subtitles drawn over the video can be moved; burned-in ones can't. */
  canDelay: boolean
}) {
  return (
    <div className={`${styles.menu} ${styles.menuSubtitles}`} role="menu" aria-label="Subtitles">
      <div className={styles.menuCol} role="group" aria-label="Subtitles">
        <div className={styles.menuLabel}>Subtitles</div>
        <Option
          selected={choice.subtitle === NO_SUBTITLES}
          label="Off"
          onSelect={() => onChange({ ...choice, subtitle: NO_SUBTITLES })}
        />
        {plan.version.subtitles.map((track, i) => (
          <Option
            key={track.id}
            selected={choice.subtitle === track.id}
            label={subtitleName(track, i)}
            detail={subtitleDetail(track)}
            onSelect={() => onChange({ ...choice, subtitle: track.id })}
          />
        ))}
      </div>
      {choice.subtitle !== NO_SUBTITLES && (
        <div className={styles.menuOffset}>
          Offset
          <span
            className={styles.stepper}
            title={canDelay ? undefined : 'Picture subtitles are drawn onto the video'}
          >
            <button
              type="button"
              disabled={!canDelay}
              aria-label="Subtitles 100 ms earlier"
              onClick={() => onDelay(delay - DELAY_STEP_MS)}
            >
              −
            </button>
            <output>{delayLabel(delay)}</output>
            <button
              type="button"
              disabled={!canDelay}
              aria-label="Subtitles 100 ms later"
              onClick={() => onDelay(delay + DELAY_STEP_MS)}
            >
              +
            </button>
          </span>
        </div>
      )}
      <div className={styles.menuFooter}>
        <RememberForTitle plan={plan} checked={forTitle} onChange={onForTitle} />
      </div>
    </div>
  )
}
