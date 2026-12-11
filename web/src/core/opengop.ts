/**
 * The codecs whose open-GOP keyframes this browser starts playing at, as after
 * a seek (`docs/streaming.md`, Open GOP). Firefox before 164 stalls on HEVC
 * segments that start on a CRA frame, and Chrome before 149 on H.264 ones that
 * don't start on an IDR frame. Nothing else has been reported.
 */
export function openGopCodecs(codecs: string[], userAgent: string): string[] {
  const version = (pattern: RegExp) => Number(pattern.exec(userAgent)?.[1] ?? Infinity)
  if (version(/Firefox\/(\d+)/) < 164) {
    return []
  }
  if (version(/Chrom(?:e|ium)\/(\d+)/) < 149) {
    return codecs.filter((codec) => codec !== 'h264')
  }
  return codecs
}
