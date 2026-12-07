import { useRef, useState, type PointerEvent } from 'react'
import { LOCALE } from '../core/locale'
import styles from './LineChart.module.css'

export interface ChartSeries {
  name: string
  /** A CSS colour, from the chart variables in `index.css`. */
  color: string
  /** One value per time. */
  values: number[]
}

interface Props {
  /** What the chart shows, for screen readers. */
  label: string
  /** Unix seconds, oldest first. */
  times: number[]
  series: ChartSeries[]
  /** How far back the chart reaches from `end`. */
  windowSeconds: number
  /** Unix seconds at the right edge. */
  end: number
  /** The top of the axis. */
  max: number
  format: (value: number) => string
  /** Samples further apart than this are drawn with a break between them. */
  gapSeconds: number
}

const WIDTH = 1000
const HEIGHT = 140

function clockTime(at: number) {
  return new Date(at * 1000).toLocaleTimeString(LOCALE, {
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
  })
}

/**
 * Lines over time with a light fill, one axis from zero to `max`, a legend
 * with the latest values, and a crosshair that reads every series at a time.
 */
export function LineChart({
  label,
  times,
  series,
  windowSeconds,
  end,
  max,
  format,
  gapSeconds,
}: Props) {
  const box = useRef<HTMLDivElement>(null)
  const [hovered, setHover] = useState<number | null>(null)
  const start = end - windowSeconds
  const first = times.findIndex((t) => t >= start)
  const from = first === -1 ? times.length : Math.max(0, first - 1)
  const x = (t: number) => ((t - start) / windowSeconds) * WIDTH
  const y = (v: number) => HEIGHT - (Math.min(v, max) / max) * HEIGHT

  // Runs of samples without a break, as index ranges.
  const runs: [number, number][] = []
  for (let i = from; i < times.length; i++) {
    const last = runs[runs.length - 1]
    if (last && times[i] - times[i - 1] <= gapSeconds) {
      last[1] = i
    } else {
      runs.push([i, i])
    }
  }
  const line = (values: number[], [a, b]: [number, number]) => {
    let d = ''
    for (let i = a; i <= b; i++) {
      d += `${i === a ? 'M' : 'L'}${x(times[i]).toFixed(1)},${y(values[i]).toFixed(1)}`
    }
    return d
  }
  const area = (values: number[], run: [number, number]) =>
    `${line(values, run)}L${x(times[run[1]]).toFixed(1)},${HEIGHT}L${x(times[run[0]]).toFixed(1)},${HEIGHT}Z`

  const move = (e: PointerEvent<HTMLDivElement>) => {
    const rect = box.current?.getBoundingClientRect()
    if (!rect || times.length === from) {
      return
    }
    const at = start + ((e.clientX - rect.left) / rect.width) * windowSeconds
    let best = from
    for (let i = from; i < times.length; i++) {
      if (Math.abs(times[i] - at) < Math.abs(times[best] - at)) {
        best = i
      }
    }
    setHover(best)
  }

  const latest = times.length - 1
  // Fewer samples can arrive while the pointer rests; an index past the end shows nothing.
  const hover = hovered !== null && hovered <= latest ? hovered : null
  const shown = hover ?? latest
  const summary =
    latest >= 0 ? series.map((s) => `${s.name} ${format(s.values[latest])}`).join(', ') : 'No data'
  const left = (i: number) => `${(x(times[i]) / WIDTH) * 100}%`
  const top = (v: number) => `${(y(v) / HEIGHT) * 100}%`

  return (
    <div className={styles.chart}>
      <ul className={styles.legend}>
        {series.map((s) => (
          <li key={s.name}>
            <span className={styles.swatch} style={{ background: s.color }} aria-hidden="true" />
            {s.name}
            <span className={styles.value}>{shown >= 0 ? format(s.values[shown]) : '—'}</span>
          </li>
        ))}
        {hover !== null && <li className={styles.at}>{clockTime(times[hover])}</li>}
      </ul>
      <div className={styles.plotRow}>
        <div className={styles.axis} aria-hidden="true">
          <span>{format(max)}</span>
          <span>{format(max / 2)}</span>
          <span>{format(0)}</span>
        </div>
        <div
          ref={box}
          className={styles.plot}
          role="img"
          aria-label={`${label}: ${summary}`}
          onPointerMove={move}
          onPointerLeave={() => setHover(null)}
        >
          <svg viewBox={`0 0 ${WIDTH} ${HEIGHT}`} preserveAspectRatio="none" aria-hidden="true">
            {[0, 0.5].map((f) => (
              <line
                key={f}
                className={styles.grid}
                x1={0}
                x2={WIDTH}
                y1={f * HEIGHT}
                y2={f * HEIGHT}
              />
            ))}
            <line className={styles.baseline} x1={0} x2={WIDTH} y1={HEIGHT} y2={HEIGHT} />
            {series.map((s) =>
              runs.map((run) => (
                <g key={`${s.name}-${run[0]}`}>
                  <path d={area(s.values, run)} fill={s.color} opacity={0.12} />
                  <path d={line(s.values, run)} className={styles.line} stroke={s.color} />
                </g>
              )),
            )}
          </svg>
          {hover !== null && (
            <>
              <div className={styles.crosshair} style={{ left: left(hover) }} />
              {series.map((s) => (
                <div
                  key={s.name}
                  className={styles.dot}
                  style={{ left: left(hover), top: top(s.values[hover]), background: s.color }}
                />
              ))}
            </>
          )}
        </div>
      </div>
      <div className={styles.time} aria-hidden="true">
        <span>{Math.round(windowSeconds / 60)} min ago</span>
        <span>now</span>
      </div>
    </div>
  )
}
