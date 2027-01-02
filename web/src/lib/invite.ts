/** Where an invite waits while someone signs in with a provider, which leaves the page. */
const KEY = 'mc-invite'

/** Keeps an invite's token, in case the provider sends them back with an error. */
export function holdInvite(token: string) {
  try {
    sessionStorage.setItem(KEY, token)
  } catch {
    // Without storage, the person opens the link again.
  }
}

export function forgetInvite() {
  try {
    sessionStorage.removeItem(KEY)
  } catch {
    // Nothing was kept.
  }
}

/**
 * Back from a provider with an error while using an invite: returns to the
 * invite, which is still good, rather than the login page. Call before the
 * first render.
 */
export function returnToInvite() {
  const error = new URLSearchParams(window.location.search).get('sign_in_error')
  if (!error || window.location.pathname !== '/') {
    return
  }
  try {
    const token = sessionStorage.getItem(KEY)
    if (token) {
      const query = `sign_in_error=${encodeURIComponent(error)}`
      window.history.replaceState(null, '', `/invite?${query}#${token}`)
    }
  } catch {
    // The login page shows the error instead.
  }
}
