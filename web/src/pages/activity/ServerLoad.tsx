import { useCallback, useState } from 'react'
import { api, type MonitorSample } from '../../api/client'
import { LineChart } from '../../components/LineChart'
import { Segmented } from '../../components/Segmented'
import { bitrate, bytes } from '../../core/labels'
import { usePoll } from '../../lib/poll'
import styles from './ServerLoad.module.css'

const KEEP_SECONDS = 3600

interface Load {
  samples: MonitorSample[]
  interval: number
  cpus: number
  memoryTotal: number
}

/** The server's samples, adding the new ones every few seconds. */
function useMonitor() {
  const [load, setLoad] = useState<Load | null>(null)
  const [error, setError] = useState<string | null>(null)
  const fetchMore = useCallback(async (since?: number) => {
    try {
      const page = await api.monitor(since)
      setError(null)
      setLoad((old) => {
        const samples = [...(since && old ? old.samples : []), ...page.samples]
        const newest = samples[samples.length - 1]?.at ?? 0
        return {
          samples: samples.filter((s) => s.at > newest - KEEP_SECONDS),
          interval: page.interval_seconds,
          cpus: page.cpus,
          memoryTotal: page.memory_total,
        }
      })
    } catch (e) {
      setError((e as Error).message)
    }
  }, [])
  const latest = load?.samples[load.samples.length - 1]?.at
  usePoll(() => void fetchMore(latest), (load?.interval ?? 5) * 1000, { now: true })
  return { load, error }
}

/** A round top for the axis: 1, 2 or 5 times a power of ten, at least `floor`. */
function niceMax(value: number, floor: number) {
  const v = Math.max(value, floor)
  const power = 10 ** Math.floor(Math.log10(v))
  const step = [1, 2, 5, 10].find((m) => m * power >= v) ?? 10
  return step * power
}

const percent = (v: number) => `${Math.round(v)}%`

type Span = '600' | '3600'

/** Bandwidth and CPU over the last ten minutes or hour, for admins. */
export function ServerLoad() {
  const { load, error } = useMonitor()
  const [span, setSpan] = useState<Span>('600')
  const windowSeconds = Number(span)
  if (error && !load) {
    return <p className={styles.muted}>Couldn't read the server's load: {error}</p>
  }
  if (!load) {
    return null
  }
  const { samples } = load
  const times = samples.map((s) => s.at)
  const end = times[times.length - 1] ?? 0
  const visible = samples.filter((s) => s.at >= end - windowSeconds)
  const peak = Math.max(0, ...visible.map((s) => Math.max(s.local_bps, s.remote_bps)))
  const latest = samples[samples.length - 1]
  const common = {
    times,
    end,
    windowSeconds,
    gapSeconds: load.interval * 3,
  }

  return (
    <div className={styles.load}>
      <div className={styles.head}>
        <Segmented
          label="Time span"
          variant="pills"
          value={span}
          onChange={setSpan}
          options={[
            { value: '600', label: '10 min' },
            { value: '3600', label: '1 hour' },
          ]}
        />
        {samples.length === 0 && (
          <span className={styles.muted}>The first samples come in a few seconds.</span>
        )}
      </div>
      <div className={styles.charts}>
        <section className={styles.panel} aria-labelledby="load-bandwidth">
          <h3 id="load-bandwidth">Bandwidth</h3>
          <LineChart
            {...common}
            label="Media sent"
            max={niceMax(peak, 1e6)}
            format={bitrate}
            series={[
              { name: 'Local', color: 'var(--chart-1)', values: samples.map((s) => s.local_bps) },
              { name: 'Remote', color: 'var(--chart-2)', values: samples.map((s) => s.remote_bps) },
            ]}
          />
        </section>
        <section className={styles.panel} aria-labelledby="load-cpu">
          <h3 id="load-cpu">CPU</h3>
          {load.cpus === 0 && samples.length > 0 && (
            <p className={styles.muted}>CPU and memory use can't be read on this system.</p>
          )}
          <LineChart
            {...common}
            label="CPU use"
            max={100}
            format={percent}
            series={[
              {
                name: 'Media Cabinet',
                color: 'var(--chart-1)',
                values: samples.map((s) => s.cpu_server),
              },
              {
                name: 'Whole machine',
                color: 'var(--chart-2)',
                values: samples.map((s) => s.cpu_system),
              },
            ]}
          />
          {latest && load.memoryTotal > 0 && (
            <p className={styles.muted}>
              Memory: Media Cabinet {bytes(latest.memory_server)} · whole machine{' '}
              {bytes(latest.memory_system)} of {bytes(load.memoryTotal)} · {load.cpus} CPUs
            </p>
          )}
        </section>
      </div>
    </div>
  )
}
