# Media Cabinet

A self-hosted media library manager and streaming server. See [docs/roadmap.md](docs/roadmap.md) for progress toward v1, [docs/decisions.md](docs/decisions.md) for the stack, and `media-cabinet-handoff/` for the product spec and designs.

## Layout

| Path | What it is |
| --- | --- |
| `crates/core` | Library model, database and migrations (`crates/core/migrations`), later the scanner and matcher |
| `crates/server` | The `media-cabinet` binary: HTTP API, OpenAPI spec, embedded web UI |
| `web` | React + TypeScript web UI (Vite) |
| `docs` | Project decisions |
| `media-cabinet-handoff` | Original spec and design handoff, for reference |

## Development

Requirements: Rust 1.97+, Node 24+, pnpm. `ffmpeg`/`ffprobe` once scanning lands.

```sh
# Backend on :8420, data in ./data
cargo run -p media-cabinet

# Web UI with hot reload on :5173, proxying /api to the backend
cd web && pnpm install && pnpm dev
```

A fake library for testing (about 40 short clips covering the spec's layouts, naming styles, editions, versions, sidecars and junk; needs ffmpeg):

```sh
scripts/make-fixtures.sh            # writes fixtures/media (gitignored); --force to regenerate
```

Demo data matching the design mockups, in its own data folder (it refuses a database that already has libraries):

```sh
CABINET_DATA_DIR=./data-demo cargo run -p media-cabinet -- seed-demo
CABINET_DATA_DIR=./data-demo cargo run -p media-cabinet
```

A throwaway server with playable media, accounts and metadata, on its own port and data folder (see [docs/testing.md](docs/testing.md)):

```sh
scripts/test-server.mjs                # until Ctrl-C
scripts/test-server.mjs -- some-tests  # runs a command against it, then stops
```

After changing API handlers, regenerate the frontend types:

```sh
cd web && pnpm api:types   # writes src/api/openapi.json and src/api/schema.d.ts
```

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

The rules beyond the formatters' defaults are listed in [CLAUDE.md](CLAUDE.md#code-style).

## Configuration

Set these in the environment, or in a `.env` file in the working directory (gitignored; environment variables take precedence).

| Variable | Default | Meaning |
| --- | --- | --- |
| `CABINET_DATA_DIR` | `./data` | Database and backups |
| `CABINET_BIND` | `0.0.0.0:8420` | Listen address |
| `CABINET_SCAN_INTERVAL_MINUTES` | `360` | Rescan each scanned root this often; `0` turns it off |
| `CABINET_WATCH` | `1` | Rescan a root shortly after its files change; `0` turns it off |
| `CABINET_FFPROBE` | `ffprobe` | ffprobe to run. Without it, the one next to `media-cabinet` (release archives and the image ship one), else the PATH's |
| `CABINET_FFMPEG` | `ffmpeg` | ffmpeg to run, for streams that aren't played directly and for subtitles; found like ffprobe |
| `CABINET_HWACCEL` | `auto` | Hardware video encoding: `auto` tries NVENC, Quick Sync, then VA-API on each GPU and uses the first that works; or `nvenc`, `qsv`, `vaapi` (or `vaapi:/dev/dri/renderD129`), or `none` for software. Checked at startup; falls back to software if it doesn't work. Can also be picked in Manage → Transcoding; when set here, it wins |
| `CABINET_TONEMAP` | `auto` | How HDR is tone-mapped for SDR screens: `auto` uses the GPU (`libplacebo`, over Vulkan) if one works, else `tonemapx` on the CPU (in the bundled ffmpeg), else `zscale`, the slowest. Can also be picked in Manage → Transcoding, which shows what was found; when set here, it wins |
| `CABINET_SERVER_NAME` | from the UI (`Media Cabinet`) | What browser tabs and apps' connect screens call this server |
| `CABINET_PUBLIC_URL` | from the UI (none) | The address people reach the server at, like `https://media.example.com`; sign-in redirects, pairing links and the URLs for Sonarr and Radarr start with it. Without it, each request's address is used (`Host`, or `X-Forwarded-Host` and `X-Forwarded-Proto` behind a proxy) |
| `CABINET_CORS_ORIGINS` | none | More origins allowed to call `/api` across sites, separated by commas, such as a TV app's dev server. Packaged TV apps are already allowed |
| `CABINET_TMDB_KEY` | built-in | Your own TMDB API key (v3) or read access token (v4), in place of the key Media Cabinet ships with; worth setting if matching ever stops |
| `CABINET_TMDB_REGION` | `US` | Country whose age ratings to show (PG-13, FSK 12…), falling back to the US |
| `CABINET_OMDB_KEY` | none | OMDb API key (free at omdbapi.com) for IMDb, Rotten Tomatoes and Metacritic ratings |
| `CABINET_TMDB_URL`, `CABINET_TMDB_IMAGES_URL` | TMDB | Other addresses for TMDB's API and images, for tests |
| `CABINET_METADATA_CATALOG` | none | Use an offline catalog instead of TMDB, e.g. `crates/core/tests/data/catalog.json` for the fixture library |
| `CABINET_MATCH_THRESHOLD` | `0.85` | Matches at or above this confidence link automatically; below go to review |
| `CABINET_OIDC_{KEY}_ISSUER`, `_CLIENT_ID`, `_CLIENT_SECRET` (or `_CLIENT_SECRET_FILE`) | none | A sign-in provider (Authentik, Keycloak, Pocket ID…), e.g. `CABINET_OIDC_AUTHENTIK_ISSUER`. Optional: `_NAME`, `_NEW_USERS` (`pending` or `active`), `_ADMIN_GROUP`, `_ALLOWED_GROUPS`, `_GROUPS_CLAIM`, `_SCOPES`, `_REDIRECT_URL`, `_ENABLED`. `_TYPE` names the provider (`keycloak`, `google`, `github`, `apple`…; `google`, `github`, `discord` and `apple` need no issuer, Apple adds `_TEAM_ID` and `_KEY_ID` with the `.p8` key as the secret); `_TYPE=oauth2` adds `_AUTHORIZE_URL`, `_TOKEN_URL`, `_USERINFO_URL` and `_ID_FIELD`, `_NAME_FIELD`, `_EMAIL_FIELD`, `_VERIFIED_FIELD`. Shown read-only in Manage → Users; see [docs/sign-in.md](docs/sign-in.md) |
| `CABINET_PASSWORD_SIGN_IN` | from the UI | `false` shows only the providers on the login page (a "Use a password" link remains) |
| `CABINET_GUEST_ACCESS` | from the UI (off) | `true` lets people continue as a guest without an account, for a demo server; see [docs/guests.md](docs/guests.md) |
| `CABINET_UPDATE_CHECK` | `true` | `false` stops checking GitHub for newer versions; see [docs/updates.md](docs/updates.md) |
| `CABINET_UPDATER_SOCKET` | `/run/cabinet-updater/updater.sock` | The updater's socket, in a volume the server and the updater share, to install updates from Manage; see `compose.yaml` |
| `RUST_LOG` | `info` | Log filter |

`media-cabinet export-settings <file>` writes the server's setup (users, libraries, sign-in, webhooks) without secrets, and `import-settings <file>` applies one; see [docs/settings-file.md](docs/settings-file.md).

The database is backed up to `cabinet.db.<timestamp>.m<migration>.bak` before any migration runs, keeping the newest three. An older version started within an hour of an update goes back to the backup from before it, so an update can be undone.

## Building

**Binary.** The UI is embedded at compile time, so build it first:

```sh
(cd web && pnpm install && pnpm build)
cargo build --release
./target/release/media-cabinet
```

If `web/dist` is missing when the server compiles, the binary still runs but serves a "Web UI not built" message. Rebuild the server after building the UI.

**Docker.** The released image is `ghcr.io/jonastar/mediacabinet`, with ffmpeg (the jellyfin-ffmpeg build the release archives ship, from `scripts/fetch-ffmpeg.sh`). [`compose.yaml`](compose.yaml) runs it with the updater, which installs updates from Manage → General ([docs/updates.md](docs/updates.md)):

```sh
docker compose up -d
```

To build the image yourself:

```sh
docker build -t media-cabinet .
docker run -p 8420:8420 -v cabinet-data:/data -v /path/to/media:/media:ro media-cabinet
```

On first start, open the web UI to create the admin account.

A GPU passed into the container is found and used on its own. For NVIDIA, use the NVIDIA container toolkit (`--gpus all`), with `NVIDIA_DRIVER_CAPABILITIES=compute,video,utility,graphics` so tone mapping can use Vulkan too. For Intel and AMD, pass the GPU in with `--device /dev/dri`; the image's ffmpeg also needs the GPU's VA driver (for example `intel-media-va-driver` or `mesa-va-drivers`) for encoding, and `mesa-vulkan-drivers` for tone mapping on the GPU. Without them, HDR is tone-mapped on the CPU.

**Remote access.** Put the server behind your own reverse proxy with HTTPS (Caddy, nginx, Traefik) or reach it over a VPN (WireGuard, Tailscale). Have the proxy pass `X-Forwarded-Proto`, so the session cookie is marked Secure.
