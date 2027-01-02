import type { PlayChoice, PlayPlan } from '../../api/client'
import { Option } from './Option'
import { RememberForTitle } from './RememberForTitle'
import { audioDetail, audioName } from '../../core/trackLabels'
import styles from './Player.module.css'

/**
 * The audio tracks, a single one shown picked like any other, and how much of
 * the track playing to send, when it can be made smaller.
 */
export function AudioMenu({
  plan,
  choice,
  onChange,
  forTitle,
  onForTitle,
}: {
  plan: PlayPlan
  choice: PlayChoice
  onChange: (next: PlayChoice) => void
  /** Picks are remembered for this show or movie, not for its library. */
  forTitle: boolean
  onForTitle: (on: boolean) => void
}) {
  return (
    <div className={`${styles.menu} ${styles.menuAudio}`} role="menu" aria-label="Audio">
      <div className={styles.menuCol} role="group" aria-label="Audio">
        <div className={styles.menuLabel}>Audio</div>
        {plan.version.audio.map((track, i) => (
          <Option
            key={track.index}
            selected={track.index === plan.audio_stream}
            label={audioName(track, i)}
            detail={audioDetail(track)}
            onSelect={() => onChange({ ...choice, audio_stream: track.index })}
          />
        ))}
      </div>
      {plan.audio_qualities.length > 1 && (
        <div className={styles.menuCol} role="group" aria-label="Audio quality">
          <div className={styles.menuLabel}>Audio quality</div>
          {plan.audio_qualities.map((option) => (
            <Option
              key={option.id}
              selected={option.id === plan.audio_quality}
              label={option.label}
              detail={option.id === 'original' ? null : 'Converted by the server'}
              onSelect={() => onChange({ ...choice, audio_quality: option.id })}
            />
          ))}
        </div>
      )}
      <div className={styles.menuFooter}>
        <RememberForTitle plan={plan} checked={forTitle} onChange={onForTitle} />
      </div>
    </div>
  )
}
