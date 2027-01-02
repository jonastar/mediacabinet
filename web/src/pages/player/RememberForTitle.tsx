import type { PlayPlan } from '../../api/client'
import { rememberLabel } from '../../core/trackLabels'
import styles from './Player.module.css'

/** Keeps the audio and subtitles for this show or movie, not for its library. */
export function RememberForTitle({
  plan,
  checked,
  onChange,
}: {
  plan: PlayPlan
  checked: boolean
  onChange: (on: boolean) => void
}) {
  return (
    <button
      type="button"
      className={styles.remember}
      role="menuitemcheckbox"
      aria-checked={checked}
      title="Otherwise they're remembered for the whole library"
      onClick={() => onChange(!checked)}
    >
      <span className={styles.checkbox} aria-hidden="true" />
      {rememberLabel(plan)}
    </button>
  )
}
