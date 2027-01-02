# Development

The backend is Rust, the web UI is React and TypeScript, the Android apps are Kotlin, and the Samsung and LG app is Preact. [decisions.md](decisions.md) has the reasons, and [roadmap.md](roadmap.md) what's done and what's next.

## Layout

| Path | What it is |
| --- | --- |
| `crates/core` | Library model, scanner, matcher, metadata, playback decisions, database and migrations |
| `crates/server` | The `media-cabinet` binary: HTTP API, streaming, embedded web UI |
| `crates/updater` | Installs updates for Docker ([updates.md](updates.md)) |
| `web` | The web UI, and `web/src/core`, which the TV app shares |
| `players/android` | Android phone and Android TV |
| `players/web` | The app for Samsung and LG TVs, packaged by `players/tizen` and `players/webos` |
| `design` | Design tokens for every app |
| `docs` | Designs, mostly one file per feature |

## Running it

You need Rust 1.97 or later, Node 24 or later, pnpm, and ffmpeg with ffprobe.

```sh
# Backend on :8420, data in ./data
cargo run -p media-cabinet

# Web UI with hot reload on :5173, proxying /api to the backend
cd web && pnpm install && pnpm dev
```

A fake library for testing (about 40 short clips covering different layouts, naming styles, editions, versions, sidecars and junk; needs ffmpeg):

```sh
scripts/make-fixtures.sh            # writes fixtures/media (gitignored); --force to regenerate
```

Demo data matching the design mockups, in its own data folder (it refuses a database that already has libraries):

```sh
CABINET_DATA_DIR=./data-demo cargo run -p media-cabinet -- seed-demo
CABINET_DATA_DIR=./data-demo cargo run -p media-cabinet
```

A throwaway server with playable media, accounts and metadata, on its own port and data folder (see [docs/testing.md](testing.md)):

```sh
scripts/test-server.mjs                # until Ctrl-C
scripts/test-server.mjs -- some-tests  # runs a command against it, then stops
```

After changing API handlers, regenerate the frontend types:

```sh
cd web && pnpm api:types   # writes src/api/openapi.json and src/api/schema.d.ts
```

After changing dependencies of the server, `web/` or `players/web/`, run `node scripts/third-party-notices.mjs`. It collects their licences in `THIRD-PARTY-NOTICES.txt`, which ships with the server, and CI fails when it's out of date.

Checks:

```sh
cargo fmt --check && cargo test && cargo clippy --all-targets
cd web && pnpm format:check && pnpm lint && pnpm build
```

## Code style

Formatting is enforced by `cargo fmt` (Rust) and `pnpm format` (oxfmt and oxlint, web). Run them before committing. The pre-commit hook in `.githooks/` rejects unformatted code; enable it once per clone:

```sh
git config core.hooksPath .githooks
```

The rules beyond the formatters' defaults are listed in [CLAUDE.md](../CLAUDE.md#code-style).

## Building

**Binary.** The UIs are embedded at compile time, so build them first:

```sh
(cd web && pnpm install && pnpm build)
(cd players/web && pnpm install && pnpm build)
cargo build --release
./target/release/media-cabinet
```

If `web/dist` is missing when the server compiles, the binary still runs but serves a "Web UI not built" message. Rebuild the server after building the UI.

**Docker:**

```sh
docker build -t media-cabinet .
docker run -p 8420:8420 -v cabinet-data:/data -v /path/to/media:/media media-cabinet
```

**Players:** see the README in each folder under [`players/`](../players/).

**Releases:** see [releasing.md](releasing.md).
