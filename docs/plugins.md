# Plugins

Dec 30, 2026 · Jonas

How other programs add features to Media Cabinet. The first kind is a fetcher: something that finds and delivers wanted episodes and movies. Status: built, except `wanted.changed` (step 4 of "Building it"), so plugins check `/wanted` from time to time. `examples/watched-folder/` is an example.

## The short version

- A plugin is a separate program that its owner runs. Cabinet doesn't install, start or host plugins, and has no list of them.
- An admin adds a plugin in Manage and gets a token. The plugin connects to Cabinet with it, so it needs no address or open port of its own.
- The connection is a WebSocket with JSON-RPC 2.0 messages. Cabinet uses it to ask the plugin things. The plugin reads wanted items, reports progress and imports files over the HTTP API that's already there.
- The plugin says what it can do and which settings it has. Cabinet shows the settings in Manage, so a simple plugin needs no UI.
- Cabinet doesn't know where files come from. It sees a title, a size, an opaque ID and perhaps a link to a page, never the name of a protocol, and it doesn't open the link.

Plugins loaded into the server were the alternative. They would need a stable binary interface or WASM, a sandbox, and could take the server down. A separate program can be written in any language.

## Adding one

1. In Manage → Integrations, an admin adds a plugin with a name, and gets a token, shown once.
2. They give the plugin the server's address and the token.
3. The plugin connects, says what it can do, and can start at once.
4. The admin fills in its settings, if it has any.

There's nothing to approve: adding the plugin is the approval.

Removing a plugin closes its connection and deletes its token, settings and acquisition reports.

## What a plugin may do

A plugin token isn't an API key. API keys act as an admin; a plugin gets a list of what's allowed, and everything else is refused.

- `GET /plugin/connect` (the WebSocket)
- `GET /wanted`
- `PUT` and `DELETE /items/{ref}/acquisition/{source}`, for its own source
- `POST /imports`

The list is the same for every plugin, and there's nothing to set up. `POST /imports` works as it does with an API key: any video the server can read that isn't in a library already, with `replace` if asked. A symlink is imported as the video it points to. So only add plugins you trust.

- **Its own source**: each plugin gets a fixed source, `plugin:<id>`, shown with the plugin's name. It can't change what Sonarr or another plugin reported.
- **Users**: a plugin is never a user. It can't read watch history, accounts or requests, and isn't told who pressed a button. Handlers that take a `Viewer` refuse it.

In `auth.rs` this is a third `Caller`, `Plugin`, and `plugin_may` is its whole list.

The token is sent as `Authorization: Bearer <token>`, for the WebSocket and for HTTP. Only its hash is stored, as for API keys.

## The connection

`GET /api/plugin/connect`, upgraded to a WebSocket. Each text frame is one JSON-RPC 2.0 message. Batches aren't supported.

| Method | Sent by | Kind | What it does |
| --- | --- | --- | --- |
| `hello` | plugin | request | Introduces itself; must come first |
| `plugin.updated` | Cabinet | notification | Settings changed; has the new values |
| `settings.check` | Cabinet | request | Are these settings valid? Sent before saving |
| `wanted.changed` | Cabinet | notification | Something changed in Wanted; read it again |
| `fetcher.search` | Cabinet | request | Find results for an item |
| `fetcher.search_series` | Cabinet | request | Find results for some of a series' episodes |
| `fetcher.pick` | Cabinet | request | Get this result |
| `fetcher.cancel` | Cabinet | request | Stop getting this item |
| `fetcher.retry` | Cabinet | request | Try again what failed |

- **Staying connected**: Cabinet pings every 30 seconds and drops a connection that misses two. Plugins reconnect by themselves, waiting longer each time, up to a minute.
- **One connection per plugin**: a new one replaces the old one.
- **Hello comes first**, within 10 seconds.
- **Missed messages** aren't kept. After `hello`, the plugin reads `/wanted`.
- **Time limits**: 30 seconds for `fetcher.search` and `fetcher.search_series`, 10 for the rest. A late answer is dropped.
- **Size limits**: 1 MB per message.

When Cabinet closes a connection, the WebSocket close code says why:

| Code | Why | Connect again? |
| --- | --- | --- |
| `1001` | The server is shutting down | yes |
| `4000` | No `hello` in time | yes, once that's fixed |
| `4001` | The same plugin connected again | no: two copies would keep replacing each other |
| `4003` | The token was replaced, or the plugin removed | no |

### hello

```json
{
  "jsonrpc": "2.0",
  "id": 1,
  "method": "hello",
  "params": {
    "protocol": 1,
    "name": "Watched folder",
    "version": "0.3.0",
    "url": "http://192.168.1.10:9000",
    "capabilities": { "fetcher": { "search": true, "cancel": false } },
    "settings": [
      { "key": "folder", "type": "text", "label": "Folder", "required": true },
      { "key": "auto", "type": "switch", "label": "Import wanted items automatically", "default": true }
    ]
  }
}
```

`url` is optional: the plugin's own page, for those that need more than settings. Manage links to it. Only `http` and `https` are accepted.

```json
{
  "jsonrpc": "2.0",
  "id": 1,
  "result": {
    "protocol": 1,
    "server_version": "2027.1.0",
    "source": "plugin:4",
    "settings": { "folder": "/data/incoming", "auto": true }
  }
}
```

## Settings

Types: `text`, `number`, `switch`, `choice` (with `options`) and `secret`. Each has a `key`, a `label`, and optionally `help`, `required` and `default`. It's a short list on purpose, not JSON Schema: every type is a control we have to build and keep.

- Cabinet stores the values and sends them in `hello` and `plugin.updated`.
- Saving first asks the plugin with `settings.check`, which answers with an error per field, or none. A plugin with nothing to check can leave the method out. Settings can therefore only be changed while the plugin is connected.
- A `secret` never goes back to the browser, which only sees whether one is set. The plugin needs the real value, so it can't be hashed: it's readable in `cabinet.db` and its backups, as sign-in providers' client secrets are.
- `export-settings` leaves plugins out in version 1.

## Fetchers

A fetcher works in two ways, and may do only the first.

**By itself.** It reads `/wanted`, gets what it can, reports through `acquisition` and hands the file over with `POST /imports`. Nothing here is new apart from the token and `wanted.changed`. It should skip items that another source is already getting.

**When asked.** With `search`, an admin gets a Find button on Wanted, on episode and movie pages in Edit mode, and on movies without a file. Adding a title by hand has Add and search, which opens the same panel; the title goes in Wanted when something is picked or the panel closes, so that a plugin working by itself doesn't get it meanwhile. It works like this:

1. The admin presses Find. Cabinet sends `fetcher.search` to each connected fetcher that supports it, and shows results per plugin as they arrive. One that fails or is slow doesn't hold up the others.
2. The admin picks a result, and Cabinet sends `fetcher.pick` to the plugin it came from.
3. From there it's the same as above: the plugin reports progress and imports. Manage → Incoming lists it.

### fetcher.search

The param is `item`, with fields as in `/wanted`: `item_id`, `kind`, `title`, `airs_at`, the series and `number`, `external_ids`, `best_height` and `cutoff_height`. The item doesn't have to be wanted. Videos in folder libraries can't be searched for.

```json
{
  "results": [
    {
      "id": "a81f",
      "title": "Big Buck Bunny (2008) 1080p",
      "size": 725106140,
      "height": 1080,
      "audio_languages": ["eng"],
      "subtitle_languages": ["eng", "nor"],
      "note": "In incoming since yesterday",
      "url": "http://192.168.1.10:9000/files/a81f"
    }
  ]
}
```

- `id` means something only to the plugin. Cabinet sends it back unread.
- `title` is required, the rest is optional. `note` is for anything else worth knowing.
- `audio_languages` and `subtitle_languages` are ISO 639 codes, two or three letters (`en`, `eng`), perhaps with a region (`pt-BR`). Leave them out when they aren't known; a plugin that only guesses from a name can say so in `note`. They're only shown: Cabinet doesn't check them against the file.
- `url` is a page about the result, which the title links to. Where it leads is up to the plugin. Only `http` and `https` are accepted; any other is left out.
- Results are shown in the plugin's order, at most 200, as plain text. Cabinet doesn't store them.

### fetcher.pick and fetcher.cancel

`pick` takes the same `item` and a `result_id`, and answers as soon as the plugin has accepted the job, not when it's done. The plugin then reports `queued` or `active`. If a result covers several episodes, it reports on each of them.

If `pick` times out, Cabinet can't know whether it was accepted. It says so, and doesn't send it again. A plugin that gets the same pick twice should treat it as one.

`cancel` takes `item_id`. Without the capability, the UI has no cancel button.

### fetcher.retry

With `"retry": true`, what the plugin reported as `failed` gets a Retry button for admins: on episode and movie pages, in Incoming and in Find. It's for when the cause is fixed, such as a folder the server couldn't read.

It takes `item_id`, and the plugin goes on from where it failed: if only the import was refused, it imports again without getting the file again. It answers `{}` once it's accepted, then reports as after a pick. If it's under way already, it answers `{}` too. Error `1` means there's nothing to go on with, so the admin has to search again.

A report that only went stale has no Retry, as the plugin may still be working on it.

The `message` of a `failed` report says why. Only admins see it, below a badge that says Failed, so it can be as long as it needs to be and name files on the server. Other messages are shown in the badge itself, and to everyone, so keep those to a few words.

### Errors

JSON-RPC's own codes, and these. A plugin's `message` is shown to the admin, so it should make sense to them.

| Code | Meaning |
| --- | --- |
| `1` | The result is gone; search again |
| `2` | The plugin isn't set up yet |
| `3` | Something the plugin depends on can't be reached |
| `4` | From Cabinet, to `hello`: it doesn't speak this protocol version |

### Paths

`POST /imports` answers once the file is in place. Copying a large one to another disk can take many minutes, so wait for it without a time limit: many HTTP clients give up after a few, Node's `fetch` after 5.

It takes a path as the server sees it. A plugin in another container must have the folder mounted at the same path. If the folder is one of its settings, it can check it in `settings.check` and say what's wrong. Mapping one path to another can come later.

## Packs

One download that covers several episodes: a few of them, a season, several seasons or a whole series. They're all the same thing here, a result that covers a list of episodes, so several seasons need nothing that one doesn't.

A plugin that can handle them says so with `"packs": true` in its `fetcher` capability. Others get nothing in this section, and Cabinet ignores `covers` from them.

### Finding them

- **Find** on an episode works as before, and packs that have the episode may be among the results.
- **Find missing episodes** is a new button, for admins in Edit mode: on a season with episodes missing, and on the series for all of them. It opens the same panel. Where nothing is missing it's called Find, for getting a season again in better quality. The one on the series leaves out specials.

Missing means it's out and has no file, whether it's monitored or not: the admin asked for these. An `offline` episode isn't missing, as its disk may only be unplugged.

The new buttons send `fetcher.search_series`, only to plugins with `packs`. `fetcher.search` stays as it is, and also gets `series`, so that the plugin knows which episodes a pack could have.

```json
{
  "series": {
    "series_id": 790,
    "title": "Example Show",
    "external_ids": [["tmdb", "57243"], ["tvdb", "78804"]],
    "episodes": [
      { "item_id": 811, "title": "Four", "number": { "style": "season", "season": 2, "number": 4 }, "airs_at": 1766534400, "best_height": 720 },
      { "item_id": 812, "title": "Five", "number": { "style": "season", "season": 2, "number": 5 }, "airs_at": 1767139200, "best_height": null }
    ],
    "cutoff_height": 1080
  },
  "find": [812]
}
```

- `series.episodes` is every episode of the series in its default order, also those that aren't out or have a file. A pack may bring any of them, and the plugin needs their IDs.
- `find` is what the admin is looking for: the missing episodes, or all of a season. In `fetcher.search` it's `item`.
- The plugin decides how to look. Searching for each of 40 episodes would take too long and bother the sources, so look for packs first. Results for single episodes are welcome too, with `covers`. The mark of a missing file, `best_height` being null, can also mean that a file's height isn't known; `find` is what counts.
- The time limit is 30 seconds, as for `fetcher.search`.

The panel lists results as the plugin sorted them. Getting everything that's missing with one press, from several results, isn't part of this: it needs rules for choosing.

### What a result covers

A source often says only "season 2", without listing the episodes. So `covers` takes either:

| `covers` | Means |
| --- | --- |
| `{ "seasons": [2] }` | All of season 2 |
| `{ "seasons": [1, 2, 3] }` | All of these seasons |
| `{ "series": true }` | Everything but specials |
| `{ "episodes": [811, 812] }` | Just these, by `item_id` |
| left out | The episode that was searched for |

- `seasons` and `episodes` can be combined: a season and two specials.
- Say what the source says. If it names a season, send `seasons`, not a list of episodes made up from it. That's how Cabinet knows it's a season pack.
- Cabinet works out which episodes a season has, in the default order, and leaves out those that aren't out yet.
- Seasons that don't exist, and IDs from other series, are ignored. A result with nothing left isn't shown. Neither is one from `fetcher.search_series` without `covers`, or one from `fetcher.search` that covers other episodes only.
- A series without seasons can only use `series` and `episodes`.

The panel then says "Season 2 · 8 episodes, 3 missing", "Seasons 1–3 · 24 episodes, 9 missing" or "S02E05, S02E06 · 2 episodes, 1 missing". Because it's a claim by the source and not a list of files, it can be wrong: see "When the files are known".

### Choosing what to get

Get on a result for one missing episode, or a movie without a file, gets it right away. On a pack, it first asks which episodes:

- **Only S02E05**, when Find was on one episode
- **Missing episodes (3)**, chosen from the start
- **All 8 episodes, also the 5 you have**

The episode that Find was on is always included, also when it has a file. Episodes that a tool is getting already are left out.

When there are files already, it also asks what to do with them:

- **Keep**, chosen from the start. The item then has several versions, and the new one plays first.
- **Delete**, once the new one is in. It warns when those files are better than what `height` says of the result.

`fetcher.pick` then has the choice, for packs:

```json
{
  "result_id": "c90d",
  "series_id": 790,
  "episodes": [
    { "item_id": 811, "replace": true },
    { "item_id": 812, "replace": false }
  ]
}
```

- `item` is there too when Find was on one episode.
- For a result without `covers`, `replace` is next to `result_id` instead, and only there when the item has a file: `{ "item": { … }, "result_id": "a81f", "replace": false }`. That goes for movies too, and for plugins without `packs`.
- Get these episodes and no others, even if the pack has more. A plugin that has to download all of it, for a source that wants that, still imports only these.
- `replace` goes along to `POST /imports` for that episode's file. With true, the old file is deleted once the new one is in place, one episode at a time, so a pack that fails halfway costs nothing. With false, both are kept.
- For a file with two episodes, use `replace` only if it's true for both. The other way round, an old file with two episodes stays until both are replaced.
- Where Cabinet says `replace`, it goes before a plugin's own setting for it.

A result for only the episode that Find was on has no `episodes`. After `fetcher.search_series` there are always `episodes`, even if it's one.

### When the files are known

The plugin should compare the files with the episodes before importing any:

- An episode that isn't among them is reported as `failed`: "Not in this pack."
- If the numbers don't fit, such as 13 files for a season of 10, the pack follows another order. Fail all of it and say so. A wrong import of a whole season is much worse than none.
- Import each file when it's done. There's no need to wait for the rest.

### Reporting and cancelling

The plugin reports on each episode, as for one. All those from one pick have the same `group`:

```json
{ "state": "active", "detail": { "progress": 0.4 }, "group": { "id": "job-17", "title": "Example Show · Season 2" } }
```

- `id` is the plugin's own, and different for each pick. `title` is shown. Like the rest of a report, `group` has to be in each one.
- Incoming shows a group as one row, "3 of 8 done", that opens to the episodes. Episode badges and Wanted stay as they are. What's done stays until the rest is, rather than for a day, so that the count is right.
- Report an episode when something changed for it, not all 40 each time.

`fetcher.cancel` with `item_id` stops one episode, and the others go on. Cancel on the group's row sends `{ "group": "job-17" }` instead: stop all that isn't done. Episodes that were imported stay.

`fetcher.retry` works the same way: `item_id` for one episode, or `group` from the group's row for all that failed of it. The row has Retry once nothing in the group is under way.

### Endpoints

- `POST /series/{id}/fetchers/{plugin}/search`, with the episodes to find
- `POST /items/{ref}/fetchers/{plugin}/pick` and `POST /series/{id}/fetchers/{plugin}/pick`, with `episodes` for a pack
- Both searches answer with `results`, where `covers.episodes` has every episode of a pack, and `episodes`, which says which of them have a file
- `POST /fetchers/{plugin}/cancel` and `POST /fetchers/{plugin}/retry`, with the group
- `group` in `PUT /items/{ref}/acquisition/{source}`, and on acquisitions

`protocol` stays `1`: everything is new and optional.

## The specification

The messages are Rust structs with `ToSchema`, added to the schemas in `openapi.json`. That gives typed messages in the format the rest of the API uses, without protobuf or another generator. OpenAPI can't say which method takes which message, so the method table above does. A test parses the examples in this document into the structs, so the two can't drift apart.

`protocol` is one number. Adding optional fields, methods or capabilities doesn't change it, and both sides ignore what they don't know. The exception is a setting of an unknown type: `hello` is refused, since nobody could fill it in. It only goes up for a breaking change, and Cabinet then answers an old plugin's `hello` with error `4`.

## Endpoints for the web UI

All need an admin. The reads go in `ADMIN_READS`.

- `GET` and `POST /plugins`, `DELETE /plugins/{id}`: list (with whether it's connected), add, remove
- `PUT /plugins/{id}/settings`: checked by the plugin, then saved; answers with the errors by setting if there are any
- `POST /plugins/{id}/token`: a new token; the old one stops working
- `POST /items/{ref}/fetchers/{plugin}/search`, `/pick`, `/cancel` and `/retry`

## Building it

1. Done: plugin tokens, the `Plugin` caller and its allowlist, with a test that tries every endpoint as a plugin.
2. Done: the connection, with `hello`, pings, `plugin.updated` and `settings.check`. The WebSocket part (`crates/server/src/rpc.rs`) knows nothing about plugins, so remote control can use it.
3. Done: Manage → Integrations, to add plugins, change their settings, and see what's connected. Wanted shows a plugin's name instead of its source (`source_name`).
4. `fetcher` without search, with `wanted.changed`.
5. Done: Find, with search, pick, cancel and retry.
6. Done: packs, from Find on an episode and from Find missing episodes on a season or series.
7. The example plugin (`examples/watched-folder/`), built alongside steps 2 to 5. Done: it imports files that match wanted items, offers them in Find, and adds made-up results, packs among them, to try Find with. It's what tests the protocol, and shows others how to write one.

## Not in version 1

- **Limits per plugin**: approving what it can do, the folders it may import from, and whether it may replace files. It was built and taken out again (Dec 30, 2026), as it was too much this early.
- **Buttons and other additions to the apps.** A plugin would describe a button (label, icon, where it goes) and what comes back (a message, a list, a form), and each app would draw it. Never HTML or JavaScript. Every place a button can go is something all the apps must then support for years, so it waits until a real plugin needs it.
- **Other kinds of plugin**, such as subtitles or metadata.

## Where the project stands

Keeping fetching in separate programs lowers the legal risk to Media Cabinet; it doesn't remove it. What we publish and recommend counts as well. So the project's own example handles files people already have, and the docs, website and store listings don't recommend plugins for downloading. This is our reasoning, not legal advice; ask a lawyer before the public release if it matters.

## Decided

Dec 30, 2026:

- **Remote control shares the WebSocket code**, with its own endpoint, messages and permissions (`docs/remote.md`, once it exists). Browsers can't set a header on a WebSocket, so players send their token as the first message.
- **API keys keep acting as an admin** for now. Only plugin tokens are limited.
- **Results may link to a page.** A link is neutral, and the plugin decides where it leads.
- **Packs get only what's missing unless told otherwise** (Dec 31), and replacing what's there is a choice each time.
- **A basic example plugin lives in this repository**, in `examples/watched-folder/`, so it changes together with the protocol.
