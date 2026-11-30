import { Check } from './icons'
import styles from './Player.module.css'

/** One choice in a menu: a name, a line about it, and a check when picked. */
export function Option({
  selected,
  label,
  detail,
  onSelect,
}: {
  selected: boolean
  label: string
  detail?: string | null
  onSelect: () => void
}) {
  return (
    <button
      type="button"
      role="menuitemradio"
      aria-checked={selected}
      className={styles.option}
      onClick={onSelect}
    >
      <span>
        <b>{label}</b>
        {detail && <small>{detail}</small>}
      </span>
      {selected && (
        <span className={styles.check}>
          <Check />
        </span>
      )}
    </button>
  )
}
