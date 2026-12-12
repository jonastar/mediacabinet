/** Preview frames for scrubbing (`docs/trickplay.md`), as the API gives them on a version. */
export interface Trickplay {
  interval_seconds: number
  width: number
  height: number
  columns: number
  rows: number
  frames: number
  /** Sheet `{n}`'s address, counting from 0. */
  url: string
}

/** Where the frame for a time is: which sheet, and the frame's box on it, in pixels. */
export interface PreviewFrame {
  url: string
  x: number
  y: number
  width: number
  height: number
  sheetWidth: number
  sheetHeight: number
}

/** The frame nearest `seconds` on the player's timeline. */
export function previewFrame(t: Trickplay, seconds: number): PreviewFrame | null {
  if (t.frames <= 0 || t.interval_seconds <= 0 || !Number.isFinite(seconds)) {
    return null
  }
  const i = Math.min(Math.max(Math.round(seconds / t.interval_seconds), 0), t.frames - 1)
  const perSheet = t.columns * t.rows
  const onSheet = i % perSheet
  return {
    url: t.url.replace('{n}', String(Math.floor(i / perSheet))),
    x: (onSheet % t.columns) * t.width,
    y: Math.floor(onSheet / t.columns) * t.height,
    width: t.width,
    height: t.height,
    sheetWidth: t.columns * t.width,
    sheetHeight: t.rows * t.height,
  }
}

/** Every sheet's address, to load ahead. */
export function sheetUrls(t: Trickplay): string[] {
  const perSheet = t.columns * t.rows
  const sheets = Math.ceil(t.frames / perSheet)
  return Array.from({ length: sheets }, (_, n) => t.url.replace('{n}', String(n)))
}
