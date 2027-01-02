import type { PlayChoice, PlayPlan } from '../../api/client'
import { Option } from './Option'
import { RememberForTitle } from './RememberForTitle'
import { delayLabel, NO_SUBTITLES } from '../../core/tracks'
import { subtitleDetail, subtitleName } from '../../core/trackLabels'
import styles from './Player.module.css'

const STEPS = [
  [-1000, '−1', '1 second earlier'],
  [-100, '−0.1', '0.1 seconds earlier'],
  [100, '+0.1', '0.1 seconds later'],
  [1000, '+1', '1 second later'],
] as const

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
  /** Picture subtitles in a file of their own aren't shown, so they can't be moved. */
  canDelay: boolean
}) {
  const step = ([ms, label, name]: (typeof STEPS)[number]) => (
    <button
      key={ms}
      type="button"
      disabled={!canDelay}
      aria-label={`Subtitles ${name}`}
      onClick={() => onDelay(delay + ms)}
    >
      {label}
    </button>
  )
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
            title={canDelay ? undefined : "Picture subtitles in a file of their own can't be shown"}
          >
            {STEPS.slice(0, 2).map(step)}
            <button
              type="button"
              className={styles.stepperValue}
              disabled={!canDelay || delay === 0}
              title={delay === 0 ? undefined : 'Back to 0'}
              aria-label={`Offset ${delayLabel(delay)}, back to 0`}
              onClick={() => onDelay(0)}
            >
              {delayLabel(delay)}
            </button>
            {STEPS.slice(2).map(step)}
          </span>
        </div>
      )}
      <div className={styles.menuFooter}>
        <RememberForTitle plan={plan} checked={forTitle} onChange={onForTitle} />
      </div>
    </div>
  )
}
