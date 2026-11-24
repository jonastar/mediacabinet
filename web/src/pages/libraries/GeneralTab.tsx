import { useState } from 'react'
import { api, type Library } from '../../api/client'
import { navigate } from '../../lib/router'
import { announce, LIBRARIES_CHANGED_EVENT } from '../manage/events'
import { SectionCard } from '../manage/ui'
import ui from '../manage/ui.module.css'
import { kindLabel } from './roots'

/** Its name and kind, and deleting it. */
export function GeneralTab({ library, onChanged }: { library: Library; onChanged: () => void }) {
  const [name, setName] = useState(library.name)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  const act = async (action: () => Promise<unknown>) => {
    setBusy(true)
    setError(null)
    try {
      await action()
      return true
    } catch (e) {
      setError((e as Error).message)
      return false
    } finally {
      setBusy(false)
    }
  }

  const rename = async () => {
    if (await act(() => api.renameLibrary(library.id, name.trim()))) {
      onChanged()
      announce(LIBRARIES_CHANGED_EVENT)
    }
  }

  const remove = async () => {
    if (!window.confirm(`Delete the library ${library.name}?`)) {
      return
    }
    if (await act(() => api.deleteLibrary(library.id))) {
      navigate('/manage')
    }
  }

  const changed = name.trim() !== '' && name.trim() !== library.name
  return (
    <>
      <SectionCard
        id="library-general"
        title="Name and type"
        footer={
          <button
            type="button"
            className={`${ui.button} ${ui.primary}`}
            disabled={!changed || busy}
            onClick={rename}
          >
            Save
          </button>
        }
      >
        <label className={ui.field}>
          Name
          <input
            className={ui.input}
            value={name}
            onChange={(e) => setName(e.target.value)}
            onKeyDown={(e) => e.key === 'Enter' && changed && rename()}
          />
        </label>
        <div className={ui.field}>
          Type
          <span style={{ fontSize: 14, color: 'var(--text)' }}>{kindLabel(library)}</span>
          <span className={ui.muted}>Set when the library was made.</span>
        </div>
        {error && (
          <p className={ui.error} role="alert">
            {error}
          </p>
        )}
      </SectionCard>
      <SectionCard
        id="library-delete"
        title="Delete library"
        description={
          library.roots.length > 0
            ? 'Remove its folders first to delete it.'
            : 'Takes it out of Media Cabinet. Nothing on disk is touched.'
        }
        aside={
          <button
            type="button"
            className={`${ui.button} ${ui.danger}`}
            disabled={busy || library.roots.length > 0}
            title={library.roots.length > 0 ? 'Remove its folders first' : undefined}
            onClick={remove}
          >
            Delete library
          </button>
        }
      />
    </>
  )
}
