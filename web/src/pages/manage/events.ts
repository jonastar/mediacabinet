/** Fired after a change to users, so the sidebar's waiting count follows. */
export const USERS_CHANGED_EVENT = 'mc:users-changed'
/** Fired after a change to a library the server sends no event for, such as a rename. */
export const LIBRARIES_CHANGED_EVENT = 'mc:libraries-changed'
/** Fired after a decision in the review queue. */
export const REVIEW_CHANGED_EVENT = 'mc:review-changed'

export function announce(event: string) {
  window.dispatchEvent(new Event(event))
}
