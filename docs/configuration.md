# Configuration

Most settings are in the web UI, under Manage. The ones here are set in the environment, or in a `.env` file in the folder the server is started from. Environment variables win over `.env`.

## Settings

| Variable | Default | Meaning |
| --- | --- | --- |
| `CABINET_DATA_DIR` | `./data` | Database and backups |
| `CABINET_BIND` | `0.0.0.0:8420` | Listen address |
| `CABINET_SCAN_INTERVAL_MINUTES` | `360` | Rescan each scanned root this often; `0` turns it off |
| `CABINET_IMPORT_SETTLE_SECONDS` | `120` | How long a file in an inbox has to be left alone before it's imported |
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
| `CABINET_OIDC_{KEY}_ISSUER`, `_CLIENT_ID`, `_CLIENT_SECRET` (or `_CLIENT_SECRET_FILE`) | none | A sign-in provider (Authentik, Keycloak, Pocket ID…), e.g. `CABINET_OIDC_AUTHENTIK_ISSUER`. Optional: `_NAME`, `_NEW_USERS` (`pending` or `active`), `_ADMIN_GROUP`, `_ALLOWED_GROUPS`, `_GROUPS_CLAIM`, `_SCOPES`, `_REDIRECT_URL`, `_ENABLED`. `_TYPE` names the provider (`keycloak`, `google`, `github`, `apple`…; `google`, `github`, `discord` and `apple` need no issuer, Apple adds `_TEAM_ID` and `_KEY_ID` with the `.p8` key as the secret); `_TYPE=oauth2` adds `_AUTHORIZE_URL`, `_TOKEN_URL`, `_USERINFO_URL` and `_ID_FIELD`, `_NAME_FIELD`, `_EMAIL_FIELD`, `_VERIFIED_FIELD`. Shown read-only in Manage → Users; see [docs/sign-in.md](sign-in.md) |
| `CABINET_PASSWORD_SIGN_IN` | from the UI | `false` shows only the providers on the login page (a "Use a password" link remains) |
| `CABINET_GUEST_ACCESS` | from the UI (off) | `true` lets people continue as a guest without an account, for a demo server; see [docs/guests.md](guests.md) |
| `CABINET_FEEDBACK_URL` | `https://mediacabinet.tv` | Where people's feedback to the developers goes; `off` sends nothing. Admins can also turn feedback off in Manage → General; see [docs/feedback.md](feedback.md) |
| `CABINET_UPDATE_CHECK` | `true` | `false` stops checking GitHub for newer versions; see [docs/updates.md](updates.md) |
| `CABINET_UPDATER_SOCKET` | `/run/cabinet-updater/updater.sock` | The updater's socket, in a volume the server and the updater share, to install updates from Manage; see [`compose.yaml`](../compose.yaml) |
| `RUST_LOG` | `info` | Log filter |

## Moving a setup to another server

`media-cabinet export-settings <file>` writes the server's setup (users, libraries, sign-in, webhooks) without secrets, and `import-settings <file>` applies one. See [settings-file.md](settings-file.md).

## Backups

The database is `cabinet.db` in the data folder. It's backed up beside it, to `cabinet.db.<timestamp>.m<migration>.bak`, before an update changes its structure, keeping the newest three. An older version started within an hour of an update goes back to the backup from before it, so an update can be undone.

These backups only cover updates. Back up the data folder yourself for anything else.

## Hardware encoding in Docker

A GPU passed into the container is found and used on its own.

**NVIDIA:** use the NVIDIA container toolkit (`--gpus all`), with `NVIDIA_DRIVER_CAPABILITIES=compute,video,utility,graphics` so tone mapping can use Vulkan too.

**Intel and AMD:** pass the GPU in with `--device /dev/dri`; the image's ffmpeg also needs the GPU's VA driver (for example `intel-media-va-driver` or `mesa-va-drivers`) for encoding, and `mesa-vulkan-drivers` for tone mapping on the GPU. Without them, HDR is tone-mapped on the CPU.

Manage → Transcoding shows what was found, and can test and pick another.

## Remote access

Put the server behind your own reverse proxy with HTTPS (Caddy, nginx, Traefik), or reach it over a VPN (WireGuard, Tailscale).

With a proxy:

- Pass `X-Forwarded-Proto`, so the session cookie is marked Secure.
- Overwrite `X-Forwarded-For` rather than adding to it, so clients can't make up an address.
- Set `CABINET_PUBLIC_URL`, or the public address in Manage → General.

[security.md](security.md) lists what isn't hardened yet. Read it before opening a server to people you don't know.
