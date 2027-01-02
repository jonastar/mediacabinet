# Media Cabinet

Self-hosted media library manager and streaming server. Rust backend (`crates/`), React + TypeScript web UI (`web/`). The stack and its reasons are in `docs/decisions.md`; progress toward v1 is tracked in `docs/roadmap.md` (tick items when they land); designs for larger features get their own `docs/{topic}.md` (e.g. `tasks.md`, `activity.md`); real-world matching cases go in `docs/matching-quirks.md` when the matcher learns to handle one; ideas for where an LLM could help go in `docs/llm-uses.md`; the product spec and designs are in `media-cabinet-handoff/`; the website and feedback relay are in `website/` (its own Cargo workspace); the logo, icons, colours and motion are in `docs/brand/` (see its README); store listing text and the script that makes store screenshots and graphics are in `docs/store/`. User-visible changes get a brief, one-line entry in the same commit, in the changelog of the app they change (`CHANGELOG.md` for the server and web UI, `players/*/CHANGELOG.md` for the players); each app has its own year-based version, and releases follow `docs/releasing.md`.

## Commands

- Backend: `cargo run -p media-cabinet` (port 8420), `cargo test`, `cargo clippy --all-targets`
- Web: `cd web && pnpm dev` (proxies `/api` to 8420), `pnpm build`, `pnpm lint`, `pnpm test`
- After changing `design/tokens.json`: `cd web && pnpm tokens`
- After changing API handlers: `cd web && pnpm api:types` (also regenerates the Android models)
- After changing dependencies: `node scripts/third-party-notices.mjs`
- Android: `cd players/android && ./gradlew :phone:assembleDebug`, `./gradlew :core:testDebugUnitTest` (see `players/android/README.md`)
- Format before committing: `cargo fmt` and `cd web && pnpm format`

## Database

- Migrations in `crates/core/migrations` are append-only: never edit an applied one (existing databases fail their checksum). Add `NNNN_name.sql`.
- Derived state (presence, release, wanted, gaps, next up) is computed, never stored.
- To read something new from every file, raise `PROBE_VERSION` (`scan/mod.rs`, ffprobe) or `INDEX_VERSION` (`index/mod.rs`); don't reset `probed_at` in a migration (`docs/tasks.md`).

## API

- Auth is deny-by-default in one place, `crates/server/src/api/auth.rs`. A new write endpoint is admin-only unless `is_own_change` lists it, and admin-only reads go in `ADMIN_READS`. Per-user handlers take the `Viewer` extractor, never "the default user".
- Breaking changes are allowed until the stable release: nothing is published yet, and the test release will still get some (fewer). Change the server and every app that uses it in the same commit (web, `players/*`, `pnpm api:types`). From the test release on, raise the minimum versions when an app breaks; from the stable release on, changes are additive (`docs/releasing.md`).

## Web UI conventions

- Plain React: routing in `web/src/lib/router.ts` (+ `components/Link.tsx`), data via `api/useApi.ts`, typed calls in `api/client.ts`. Add libraries only when needed.
- Styles are CSS Modules using the design tokens in `index.css`; reference designs are in `media-cabinet-handoff/design/screens/Hybrid*.dc.html`, and for series, movie and episode pages in `docs/detail-pages.md`.
- State wording per Watch/Manage mode lives in `lib/wording.ts`; controls for features not built yet are shown disabled with a title. Only admins get Manage mode (`useMode`, switched by the Edit mode switch on media pages) and Manage (`pages/manage/`, under `/manage`, with its own sidebar; build its pages from `pages/manage/ui.tsx`).
- Try the UI on playable media with the test server (`docs/testing.md`): `scripts/test-server.mjs`, or `scripts/test-server.mjs -- <command>` for automated tests. It has its own ports (8521, 8522) and data (`data-test/`), so it never touches a real server.
- Try the UI with demo data: `CABINET_DATA_DIR=./data-demo cargo run -p media-cabinet -- seed-demo`, then run the server and `pnpm dev`. The first visit asks for an account; it takes over the demo's admin and its watch history.

## Code style

- Never put the body of an `if`, `else`, `for`, `while` or `let ... else` on the same line as its condition. Always braces, body on its own line:

  ```ts
  if (ready) {
    start()
  }
  ```

  This also applies to Rust `if`/`else` used as an expression (`let v = if a { 1 } else { 2 };` is not allowed). Enforced by `rustfmt.toml` and oxlint `curly: all` plus oxfmt.
- Web: no semicolons, single quotes, 100-column lines (oxfmt).
- Rust: rustfmt defaults otherwise.
