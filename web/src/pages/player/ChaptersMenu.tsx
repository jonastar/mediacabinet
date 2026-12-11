import { chapterAt, chapterName, type Chapter } from '../../core/chapters'
import { clock } from '../../core/labels'
import { Option } from './Option'
import styles from './Player.module.css'

/** The file's chapters, to jump to one; the one playing is ticked. */
export function ChaptersMenu({
  chapters,
  position,
  onSeek,
}: {
  chapters: Chapter[]
  position: number
  onSeek: (seconds: number) => void
}) {
  const playing = chapterAt(chapters, position)
  return (
    <div className={`${styles.menu} ${styles.menuChapters}`} role="menu" aria-label="Chapters">
      <div className={styles.menuCol} role="group" aria-label="Chapters">
        <div className={styles.menuLabel}>Chapters</div>
        {chapters.map((c, i) => (
          <Option
            key={c.start_seconds}
            selected={i === playing}
            label={chapterName(chapters, i)}
            detail={clock(c.start_seconds)}
            onSelect={() => onSeek(c.start_seconds)}
          />
        ))}
      </div>
    </div>
  )
}
