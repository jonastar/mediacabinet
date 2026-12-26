import { hasMediaSource } from '../../core/stream'

export const loadHls = () => import('hls.js').then(({ default: Hls }) => Hls)

/**
 * Starts loading hls.js before it's known to be needed, so a stream doesn't
 * wait for it after the server answers. Direct play just leaves it cached.
 */
export function preloadHls() {
  if (hasMediaSource()) {
    loadHls().catch(() => undefined)
  }
}
