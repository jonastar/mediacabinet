/**
 * Every format the apps check a device for, by the names the server uses
 * (ffprobe's), with a MIME type to test each. Settings list all of them, and
 * grey out what a device doesn't play.
 */
export const VIDEO_TYPES: [string, string][] = [
  ['h264', 'video/mp4; codecs="avc1.640028"'],
  // Main 10: most HEVC files are 10-bit, and browsers that only decode 8-bit
  // would otherwise be sent a copy they can't play.
  ['hevc', 'video/mp4; codecs="hvc1.2.4.L153.B0"'],
  ['av1', 'video/mp4; codecs="av01.0.08M.08"'],
  ['vp9', 'video/mp4; codecs="vp09.00.10.08"'],
]

export const AUDIO_TYPES: [string, string][] = [
  ['aac', 'audio/mp4; codecs="mp4a.40.2"'],
  ['mp3', 'audio/mpeg'],
  ['opus', 'audio/mp4; codecs="opus"'],
  ['flac', 'audio/mp4; codecs="flac"'],
  ['ac3', 'audio/mp4; codecs="ac-3"'],
  ['eac3', 'audio/mp4; codecs="ec-3"'],
]

export const CONTAINER_TYPES: [string, string][] = [
  ['mp4', 'video/mp4'],
  ['webm', 'video/webm'],
  ['mkv', 'video/x-matroska'],
]

export const HDR_FORMATS = ['hdr10', 'hlg', 'dolby_vision']
