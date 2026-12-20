import type { NowPlayingStream } from '../../api/client'
import { episodePath, itemPath } from '../../lib/router'

/** Where a playing item's page is. */
export function itemLink(item: NowPlayingStream['item']) {
  if (item.kind === 'episode' && item.series_id) {
    return episodePath(item.series_id, item.id, item.library_id)
  }
  return itemPath(item.id, item.library_id)
}
