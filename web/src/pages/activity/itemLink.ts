import type { NowPlayingStream } from '../../api/client'

/** Where a playing item's page is. */
export function itemLink(item: NowPlayingStream['item']) {
  if (item.kind === 'episode' && item.series_id) {
    return `/tv/${item.series_id}/${item.id}`
  }
  return `/movies/${item.id}`
}
