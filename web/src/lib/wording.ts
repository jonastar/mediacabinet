import type { Episode } from '../api/client'
import { liveAcquisition, stateOf, unavailableBadge, watchBadge, type Badge } from '../core/wording'
import type { Mode } from './prefs'

export {
  acquisitionLabel,
  failureOf,
  liveAcquisition,
  stateOf,
  unavailableBadge,
  type Badge,
  type ItemState,
  type Tone,
} from '../core/wording'

/** The design's wording per state: friendly in Watch mode, system states in Manage. */
export function episodeBadge(e: Episode, mode: Mode, isUpNext: boolean): Badge {
  if (mode !== 'manage') {
    return watchBadge(e, isUpNext)
  }
  switch (stateOf(e)) {
    case 'present':
      return { label: 'present', tone: 'available' }
    case 'offline':
      return { label: 'offline', tone: 'missing' }
    case 'absent':
      return liveAcquisition(e) ? unavailableBadge(e) : { label: 'absent', tone: 'neutral' }
    case 'upcoming':
      return { label: 'upcoming', tone: 'upcoming' }
    case 'unannounced':
      return { label: 'no date', tone: 'neutral' }
  }
}
