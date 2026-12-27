import { LOCALE } from './locale.ts'

/** Dates and lengths as the apps write them. */

const DAY = 86400

/** Local midnight of the day `d` falls on. */
export function startOfDay(d: Date): Date {
  return new Date(d.getFullYear(), d.getMonth(), d.getDate())
}

/**
 * The local day something airs on. A date with no known time is stored as the
 * end of that day in UTC, so it keeps that date wherever the viewer is.
 */
export function airDay(airsAt: number, timeKnown: boolean): Date {
  if (timeKnown) {
    return startOfDay(new Date(airsAt * 1000))
  }
  const d = new Date((airsAt - DAY / 2) * 1000)
  return new Date(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate())
}

const dayFormat = new Intl.DateTimeFormat(LOCALE, {
  weekday: 'short',
  day: 'numeric',
  month: 'short',
})

const weekdayFormat = new Intl.DateTimeFormat(LOCALE, { weekday: 'short' })

/** `Fri`. */
export const airWeekday = (seconds: number, timeKnown: boolean) =>
  weekdayFormat.format(airDay(seconds, timeKnown))

/** `Fri 30 Oct`. */
export const airShortDay = (seconds: number, timeKnown: boolean) =>
  dayFormat.format(airDay(seconds, timeKnown))

/** A length for display, e.g. `1 h 42 min`. Null when it isn't known. */
/** The runtime of many titles together: `14 h 5 min`, or `212 days` from two days up. */
export function totalRuntime(seconds: number): string {
  const days = seconds / 86400
  if (days >= 2) {
    return `${Math.round(days).toLocaleString(LOCALE)} days`
  }
  return runtime(seconds) ?? '0 min'
}

export function runtime(seconds: number | null | undefined) {
  if (!seconds) {
    return null
  }
  const m = Math.round(seconds / 60)
  if (m === 0) {
    return 'Under 1 min'
  }
  return m >= 60 ? `${Math.floor(m / 60)} h ${m % 60} min` : `${m} min`
}
