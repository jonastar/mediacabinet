/**
 * Whose password a form is about, for password managers: without it they can't
 * tell which saved login to fill in or update. Not shown.
 */
export function AccountName({ name }: { name: string }) {
  return <input type="text" name="username" autoComplete="username" value={name} readOnly hidden />
}
