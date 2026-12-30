/**
 * Puts `token` in place of `start` to `end`, with a space between it and a
 * token or bracket beside it. Text beside it is left alone, so `S` and `E` can
 * go right before a number; only a tag such as `[tmdbid-{tmdb}]` is kept off it.
 */
export function insertToken(value: string, token: string, start: number, end: number) {
  const before = value.slice(0, start)
  const after = value.slice(end)
  const isTag = token.startsWith('[')
  // The extension follows a dot, never a space.
  const spaceBefore = token !== '{ext}' && (isTag ? /[^\s/]$/ : /[}\])]$/).test(before)
  const spaceAfter = (isTag ? /^[^\s/.]/ : /^[{[(]/).test(after)
  const head = before + (spaceBefore ? ' ' : '') + token
  return { value: head + (spaceAfter ? ' ' : '') + after, cursor: head.length }
}
