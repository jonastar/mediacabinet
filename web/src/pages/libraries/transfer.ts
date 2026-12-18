import type { TransferMode } from '../../api/client'

/** What importing does to a file in an inbox, by the library's setting. */
export const TRANSFER_NOTE: Record<TransferMode, string> = {
  hardlink:
    'It’s hard linked into the library, so it stays in the inbox too; copied when that isn’t possible.',
  copy: 'It’s copied into the library, so it stays in the inbox too.',
  move: 'It’s moved into the library, out of the inbox.',
}
