# Feedback

Dec 27, 2026 · Jonas

How people tell the developers about bugs and ideas from inside Media Cabinet, and get an answer there, without a GitHub account. Status: design agreed, with [mockups](https://claude.ai/artifact/GhnUxW7gqC2PfzS2ToJLMZ). Built so far: a form on the website, and a relay that files each message as an issue (`website/`). Threads, replies and statuses, and everything in the apps, aren't.

This isn't the same as flags. A flag tells the *server's admin* that a movie or episode is bad (`docs/media-states.md`). Feedback tells *us* that Media Cabinet is. The form points to "Report a problem" for trouble with a title.

## How it travels

```
user ⇄ their Media Cabinet server ⇄ mediacabinet.tv feedback API ⇄ private GitHub issue ⇄ developers
        (keeps a copy)               (keeps the threads)
```

- **The feedback API** is part of the website. It keeps threads in SQLite, so nothing is lost while GitHub is down, and mirrors each one to an issue. The GitHub token is only here, since a secret shipped in an app isn't one.
- **A Media Cabinet server** sends its users' feedback and keeps a copy of each thread. It asks for updates about every 15 minutes while it has open threads, and when someone opens My feedback. Nothing is pushed to it: most servers are behind a home router.
- **Each thread has its own secret key**, given to the server that made it. There are no accounts and no server id, so nothing in a thread says which others came from the same server.
- **If the API can't be reached**, the server keeps the message as "Not sent yet" and tries again.

## In Media Cabinet

- **Send feedback** in the user menu opens the form: bug, idea or something else, a message, and technical details that are shown first and can be left out.
- **My feedback**, also in the user menu, is always there. It lists what you sent, with each thread's status, replies and a reply box. A count in the menu and a dot on the avatar show there's something new: a reply or a new status.
- People see only their own. The server's admin can still read them in the database.
- **Guests** can send, but have no My feedback, since their account is temporary. They're told they won't see a reply.
- **TV apps** show a QR code and a short code for a page on the user's own server, so the thread ends up in their My feedback.
- **An admin can turn it off** in Manage → General. What was sent stays, but nothing new is sent or fetched.

## Status

| Shown | On GitHub |
| --- | --- |
| nothing | an open issue |
| Planned | open, with the label `planned` |
| In progress | open, with the label `in progress`, which wins over `planned` |
| Fixed, Implemented or Done | closed as completed: the word is for a bug, an idea or something else |
| Closed | closed as not planned, or as a duplicate |
| Not sent yet | only on the user's server |

- If a completed issue has a milestone, its name is the version: "Fixed in 2026.4.0".
- Each change is a line in the thread, with its date.
- A reply from the user opens a closed issue again.
- The API sends the state (`open`, `planned`, `in_progress`, `done`, `closed`) and the version, and the apps choose the words. A state an app doesn't know shows as nothing.

## Answering

Developers work in the private repository. A comment that starts with `/reply` goes to the user, without that word; every other comment stays internal, so a note can't slip out by accident. The user's replies arrive as comments. The API asks GitHub for changes about once a minute, which needs no webhook.

## What's sent

Only the message is required. Titles, file names and paths, server addresses and user names are never added to the details. Nothing is sent until someone presses Send.

Threads are deleted from the API and GitHub 12 months after they're closed. The copy on the user's server stays.

## Abuse

- 10 new threads an hour from one address (one /64 for IPv6), and 200 a day in all. Everyone on a Media Cabinet server shares its address. Replies need limits of their own.
- On GitHub, everything people write goes in code blocks, so it can't mention anyone, link to other issues, or load images.
- Messages and email addresses are never logged.

## What's built: the relay

`POST /api/feedback`, as JSON. It answers `204`, or an error status with `{ "error": "…" }`, which can be shown as it is. Servers stay on old versions for a long time, so once they use it, fields are only ever added and unknown ones are ignored.

| Field | |
| --- | --- |
| `message` | Required, up to 5,000 characters. Its first line becomes the issue's title. |
| `kind` | `bug`, `idea` or `other`. Anything else counts as `other`. |
| `email` | For a reply. Only the website's form asks for it, since it has no thread to come back to. |
| `details` | Names and values, both text: up to 30, with names up to 40 characters and values up to 500. |
| `leave_empty` | Hidden on the page. If it's filled in, a bot did it: the answer is the usual one and nothing is filed. |

Details in use: `app` (`web`, `android`, `tizen`, `webos`), `app_version`, `server_version`, `platform`, `screen`, `browser`.

The page at mediacabinet.tv/feedback is for people who can't connect to their server. It takes details after a `#`, such as `/feedback#app=tizen&app_version=2026.1.0`, which browsers don't send to the server.

## Still to do

- [ ] Feedback API: threads in SQLite, their keys, replies, statuses, sync with GitHub, deletion after 12 months; a volume and backups for the database
- [ ] Server: tables, endpoints for every user (`is_own_change`), sending and fetching, the admin setting
- [ ] Web UI: Send feedback, My feedback, the count and dot
- [ ] Android: the same
- [ ] TV apps: the code screen
- [ ] Privacy policy: feedback from the apps, conversations, and the 12 months
- [ ] Later, if needed: screenshots, which can show a private library and need somewhere to be stored
