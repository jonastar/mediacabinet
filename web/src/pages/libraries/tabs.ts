export const TABS = [
  { id: 'folders', label: 'Folders' },
  { id: 'naming', label: 'Naming' },
  { id: 'new-items', label: 'New items & inbox' },
  { id: 'metadata', label: 'Metadata & artwork' },
  { id: 'general', label: 'General' },
] as const

export type LibraryTab = (typeof TABS)[number]['id']

export const isLibraryTab = (tab: string): tab is LibraryTab => TABS.some((t) => t.id === tab)
