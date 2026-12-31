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

The list is the same for every plugin, and there's nothing to set up. `POST /imports` works as it does with an API key: any video the server can read, with `replace` if asked. So only add plugins you trust.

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
| `fetcher.pick` | Cabinet | request | Get this result |
| `fetcher.cancel` | Cabinet | request | Stop getting this item |

- **Staying connected**: Cabinet pings every 30 seconds and drops a connection that misses two. Plugins reconnect by themselves, waiting longer each time, up to a minute.
- **One connection per plugin**: a new one replaces the old one.
- **Hello comes first**, within 10 seconds.
- **Missed messages** aren't kept. After `hello`, the plugin reads `/wanted`.
- **Time limits**: 30 seconds for `fetcher.search`, 10 for the rest. A late answer is dropped.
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

**When asked.** With `search`, an admin gets a Find button on Wanted, and on episode and movie pages in Edit mode:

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

### Errors

JSON-RPC's own codes, and these. A plugin's `message` is shown to the admin, so it should make sense to them.

| Code | Meaning |
| --- | --- |
| `1` | The result is gone; search again |
| `2` | The plugin isn't set up yet |
| `3` | Something the plugin depends on can't be reached |
| `4` | From Cabinet, to `hello`: it doesn't speak this protocol version |

### Paths

`POST /imports` takes a path as the server sees it. A plugin in another container must have the folder mounted at the same path. If the folder is one of its settings, it can check it in `settings.check` and say what's wrong. Mapping one path to another can come later.

## The specification

The messages are Rust structs with `ToSchema`, added to the schemas in `openapi.json`. That gives typed messages in the format the rest of the API uses, without protobuf or another generator. OpenAPI can't say which method takes which message, so the method table above does. A test parses the examples in this document into the structs, so the two can't drift apart.

`protocol` is one number. Adding optional fields, methods or capabilities doesn't change it, and both sides ignore what they don't know. The exception is a setting of an unknown type: `hello` is refused, since nobody could fill it in. It only goes up for a breaking change, and Cabinet then answers an old plugin's `hello` with error `4`.

## Endpoints for the web UI

All need an admin. The reads go in `ADMIN_READS`.

- `GET` and `POST /plugins`, `DELETE /plugins/{id}`: list (with whether it's connected), add, remove
- `PUT /plugins/{id}/settings`: checked by the plugin, then saved; answers with the errors by setting if there are any
- `POST /plugins/{id}/token`: a new token; the old one stops working
- `POST /items/{ref}/fetchers/{plugin}/search`, `/pick` and `/cancel`

## Building it

1. Done: plugin tokens, the `Plugin` caller and its allowlist, with a test that tries every endpoint as a plugin.
2. Done: the connection, with `hello`, pings, `plugin.updated` and `settings.check`. The WebSocket part (`crates/server/src/rpc.rs`) knows nothing about plugins, so remote control can use it.
3. Done: Manage → Integrations, to add plugins, change their settings, and see what's connected. Wanted shows a plugin's name instead of its source (`source_name`).
4. `fetcher` without search, with `wanted.changed`.
5. Done: Find, with search, pick and cancel.
6. The example plugin (`examples/watched-folder/`), built alongside steps 2 to 5. Done: it imports files that match wanted items, offers them in Find, and adds made-up results to try Find with. It's what tests the protocol, and shows others how to write one.

## Not in version 1

- **Limits per plugin**: approving what it can do, the folders it may import from, and whether it may replace files. It was built and taken out again (Dec 30, 2026), as it was too much this early.
- **Buttons and other additions to the apps.** A plugin would describe a button (label, icon, where it goes) and what comes back (a message, a list, a form), and each app would draw it. Never HTML or JavaScript. Every place a button can go is something all the apps must then support for years, so it waits until a real plugin needs it.
- **Searching for a whole season.** A result may already cover several episodes.
- **Other kinds of plugin**, such as subtitles or metadata.

## Where the project stands

Keeping fetching in separate programs lowers the legal risk to Media Cabinet; it doesn't remove it. What we publish and recommend counts as well. So the project's own example handles files people already have, and the docs, website and store listings don't recommend plugins for downloading. This is our reasoning, not legal advice; ask a lawyer before the public release if it matters.

## Decided

Dec 30, 2026:

- **Remote control shares the WebSocket code**, with its own endpoint, messages and permissions (`docs/remote.md`, once it exists). Browsers can't set a header on a WebSocket, so players send their token as the first message.
- **API keys keep acting as an admin** for now. Only plugin tokens are limited.
- **Results may link to a page.** A link is neutral, and the plugin decides where it leads.
- **A basic example plugin lives in this repository**, in `examples/watched-folder/`, so it changes together with the protocol.
