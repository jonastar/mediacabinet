# Settings file

A JSON file of how a server is set up, to move it, keep it or set up a test server.

```sh
media-cabinet export-settings settings.json   # never over an existing file
media-cabinet import-settings settings.json
```

Both work on the database in `CABINET_DATA_DIR`. Stop the server before importing: new folders are queued for a scan, which starts when it next does.

- **Holds:** the server's name and public address (`server`), users, libraries with their folders, layouts, inboxes and default quality profile (by name, empty for none), sign-in settings and providers, and webhooks.
- **Doesn't hold:** titles, files, matches, watch history, sessions, API keys, the quality profiles themselves, or anything set by environment variables. For all of it but the last, copy `cabinet.db`.
- **Secrets** are never exported: passwords, provider client secrets and webhook secrets. An import may have them (`password`, `client_secret`, `secret`). Without them, users have no password until an admin sets one, providers are left out, and webhooks get a new secret, which is printed. Exports still have email addresses and webhook URLs, so keep them private.
- **Importing** matches by name, folders by path, providers by key and webhooks by URL. What exists is changed to match, the rest is added, and nothing is removed, so it can be run again. Libraries take the file's order, with any others after them. It stops at the first invalid entry, keeping what it already did; folders that can't be reached are skipped with a note.
- **Relative paths** are from the file's folder.
- **First-run setup:** importing marks it done, so admins aren't sent to `/onboard` (nor are they after `seed-demo`).

`testing/settings.json` is an example. A `version` newer than the server knows is refused.
