import type { LinkedFile, Version } from '../../api/client'
import { resolution } from '../../lib/format'

/** `Extended · 2160p`. */
export function versionName(f: LinkedFile) {
  return (
    [f.edition, resolution(f.height, f.width), f.part ? `part ${f.part}` : null]
      .filter(Boolean)
      .join(' · ') || 'Main version'
  )
}

/** `files` in the order the server ranks them in, then what isn't playable now. */
export function ranked(files: LinkedFile[], versions: Version[] | null) {
  const rank = (f: LinkedFile) => {
    const i = versions?.findIndex((v) => v.file_id === f.file_id) ?? -1
    return i < 0 ? Number.MAX_SAFE_INTEGER : i
  }
  return [...files].sort((a, b) => rank(a) - rank(b))
}
