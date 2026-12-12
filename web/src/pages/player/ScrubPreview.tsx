import { previewFrame, type Trickplay } from '../../core/trickplay'
import { clock } from '../../core/labels'
import styles from './Player.module.css'

/** How wide the frame shows, in CSS pixels. */
const SHOWN_WIDTH = 240

/**
 * Over the timeline while hovering or dragging it: the frame at that point,
 * when the file has preview frames, with the time and the chapter under it.
 */
export function ScrubPreview({
  trickplay,
  seconds,
  fraction,
  chapter,
}: {
  trickplay: Trickplay | null
  seconds: number
  /** Where along the timeline, 0 to 1. */
  fraction: number
  chapter: string | null
}) {
  const frame = trickplay ? previewFrame(trickplay, seconds) : null
  const scale = frame ? SHOWN_WIDTH / frame.width : 1
  const half = frame ? SHOWN_WIDTH / 2 : 40
  return (
    <div
      className={styles.scrubPreview}
      style={{ left: `clamp(${half}px, ${fraction * 100}%, calc(100% - ${half}px))` }}
      aria-hidden="true"
    >
      {frame && (
        <div
          className={styles.scrubFrame}
          style={{
            width: frame.width * scale,
            height: frame.height * scale,
            backgroundImage: `url("${frame.url}")`,
            backgroundSize: `${frame.sheetWidth * scale}px ${frame.sheetHeight * scale}px`,
            backgroundPosition: `${-frame.x * scale}px ${-frame.y * scale}px`,
          }}
        />
      )}
      {chapter && <span className={styles.scrubChapter}>{chapter}</span>}
      <span className={styles.scrubTime}>{clock(seconds)}</span>
    </div>
  )
}
