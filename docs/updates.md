# Updates

Nov 29, 2026 · Jonas

How a server learns there's a new release, and how it gets installed. There are two parts. The server checks GitHub for new releases and tells admins, which works for every install. A separate, optional **updater** container holds the Docker socket and replaces the server's container when asked. Media Cabinet never gets the socket. Status: built (`crates/server/src/updates.rs`, `crates/updater`, migration 0027).

## Why a separate updater

Access to the Docker socket is root on the host. Media Cabinet is often reachable from the internet, runs ffmpeg on files people download and serves an API to many apps, so a bug in any of those must not reach the host. A container also can't replace itself: once it stops, nothing is left running to start the new one.

So the socket goes to a small process whose only job is updating Media Cabinet, behind an API that can do nothing else. If the server were taken over, the worst an attacker could do through the updater is install the newest official image.

## Image tags

The release workflow pushes the exact version (`2026.2.0`) when the tag is pushed. When the draft release is **published**, its `tags` job moves these tags to it, so nobody gets an unreviewed draft:

| Tag | Follows | For |
| --- | --- | --- |
| `latest` | the highest released version | most installs, and automatic updates |
| `2026` | the highest `2026.*` | staying within a year |
| `2026.2` | patches to 2026.2 | fixes only |
| `2026.2.0` | nothing, fixed | pinning by hand |

A tag only moves when the release is the newest it follows: a patch to an older line (`2026.1.3` after `2026.2.0`) moves `2026.1` and leaves `2026` and `latest` alone. The same job marks the release as GitHub's latest when it moves `latest`. Tags are moved with `docker buildx imagetools create`, so nothing is rebuilt.

**The tag a container runs is its update channel.** The updater pulls the tag the container already uses and never rewrites it, so the compose file stays true: a later `docker compose up -d` gets the same image, not an older one. A container pinned to an exact version isn't updated, and Manage says why.

## Checking for releases

- The server lists the repository's releases (`GET https://api.github.com/repos/mediacabinet/mediacabinet/releases`) and keeps those tagged `server/v*`, leaving out drafts and prereleases. `/releases/latest` won't do, because the players release from the same repository.
- It checks 10 minutes after starting and then every 12 hours, and when an admin presses **Check now**. Requests carry `If-None-Match`, so an unchanged list doesn't count against GitHub's limit of 60 unauthenticated requests an hour.
- Versions are compared as `YEAR.N.PATCH` (`cabinet_updater::version`). A `-dev` build is older than the version it's working toward, so `2026.2.0-dev` is offered `2026.2.0`.
- What GitHub said is kept in memory, and asked again after a restart. A failed check is shown, and the releases from the last check that worked stay.
- The first check that finds a release newer than any announced before emits `update.available` (`{ "version" }`) for the event stream and webhooks. `server_setting.update_announced` remembers it, so a restart doesn't announce it again.
- The request carries `User-Agent: media-cabinet/<version>` and nothing else: no server id, no counts, no telemetry. `CABINET_UPDATE_CHECK=false` turns checking off.
- The image sets `CABINET_INSTALL=docker`, so the server knows how it was installed and shows the right instructions. Without it, the server assumes a release archive.

## The updater

### What it is

It's the same binary and image, run as `media-cabinet updater`, so there's nothing extra to build, version or release. The code is `crates/updater`. It talks to Docker's Engine API over the Unix socket (`DOCKER_HOST=unix://…`, or `/var/run/docker.sock`) with `reqwest`, using unversioned paths, and keeps containers as JSON. Settings it doesn't know about are carried over unchanged when it recreates one. It only runs on Unix.

`compose.yaml` in the repository is the example, with the updater in it. To update by hand instead, remove the `updater` service and volume.

The updater serves its API on a Unix socket, `/run/cabinet-updater/updater.sock` (`CABINET_UPDATER_SOCKET` changes it), in a volume it shares with the server. There's no token: reaching the socket is the permission, and only containers given the volume can. Nothing is published, and nothing else on the compose network can call it. The socket allows anyone who can reach it (mode `0666`), so the server may run as another user; the volume is what limits who that is. On startup, the updater replaces a socket left by one that stopped.

The server looks for the socket each time it needs the updater, as the updater may start after it. No socket means no updater. A socket nothing listens on, such as one left after the updater was removed, shows as an updater that can't be reached.

### What it may do

- It acts only on the one container labelled `tv.mediacabinet.updater.target=true`, and only if that container runs `ghcr.io/mediacabinet/mediacabinet` (`CABINET_UPDATER_IMAGE` changes this, for tests and forks). If it finds no such container, more than one, or a different image, it refuses and says why in its status.
- It pulls only the tag that container already runs. It takes no image names, tags, versions or container settings from the caller.
- It doesn't install an image whose `org.opencontainers.image.version` label is older than the one running, so a tag moved backwards by mistake can't downgrade anyone.
- A socket proxy that only allows certain endpoints adds little here. Pulling, creating, starting and removing containers are what it needs, and creating a container is already root on the host. The limits are in the updater's own API instead.

### Its API

It's versioned (`/v1`) and as small as possible, because a server and an updater from different releases have to work together. Fields are only ever added (`crates/updater/src/wire.rs`). There's no authentication beyond reaching the socket.

| Endpoint | Does |
| --- | --- |
| `GET /v1/health` | `ok`, for the image's health check. |
| `GET /v1/status` | Its version and state (`idle`, `pulling`, `replacing`, `waiting_for_health`, `rolling_back`). The target: container, image, tag, the running image's version, and whether it's pinned. Why it can't update, if it can't. The last update: from, to, when, result (`updated`, `up_to_date`, `rolled_back`, `failed`), error, and the failed container's last 200 log lines. |
| `POST /v1/update` | Starts an update and returns `202`, or `409` with the reason when one is running, the target is pinned or there's no target. Progress is read from the status. |

### Replacing the container

1. Pull the tag. If its image is the one running, stop: `up_to_date`.
2. Build the new container's settings from the running one's, with the tag as its image (`recreate.rs`). Values the old **image** set are left out (environment entries, command, entrypoint, working directory, user, health check, stop signal, labels with the same value, exposed ports, volumes), so the new image's defaults apply. Docker merges image values into a container's settings, so copying them unchanged would keep the old image's defaults for good. Its host name is left out when it was the old id. On each network, only what was set is kept: aliases (not the old id), IP settings, links and driver options. Networks after the first are joined after creating it.
3. Rename the running container `<name>-previous`, create the new one under the original name, stop the old one (30 seconds, then killed) and start the new one. If creating or stopping fails, the old container gets its name back and keeps running.
4. Wait for Docker to report the new one healthy. The image's `HEALTHCHECK` runs `media-cabinet healthcheck`, which asks `/api/health` on this machine, or the updater's `/v1/health` on its socket, as both run from the image. It gets 10 minutes to start, as migrating a large database is slow, and the updater waits 11. A container without a health check counts as healthy after running for 30 seconds.
5. When it's healthy, remove the old container, and its image if nothing else uses it.
6. When it stops, turns unhealthy or runs out of time: keep its logs for the status, remove it, give the old container its name back and start it (`rolled_back`).

If the updater restarts while an update is in progress, it finds the `<name>-previous` container on startup. It keeps the new container if it's running and healthy, and otherwise goes back to the previous one.

After a rollback, the tag still points at the version that failed. Restarting the container keeps the old version, since Docker runs containers by image id, but `docker compose pull && docker compose up -d` would install the failed version again. Automatic updates don't try a version again once it has failed. An admin can still try it with Update now.

### The updater's own version

The updater doesn't update itself. Its one job is changing the server's image; checking for releases, migrating, backing up and restoring are all the server's. Replacing its own container would need a second copy to hand over to, and that's the most fragile part of the whole flow for little gain: the updater is small, and its API only gains fields, so an old updater keeps working with newer servers. When it's older than the server, Manage says so, with `docker compose pull updater && docker compose up -d updater`.

## Migrations and rollback

Going back after a migration needs the database from before it, and sqlx refuses to start an older binary on a database with migrations it doesn't know. This works the same for every install, Docker or not (`crates/core/src/db.rs`):

- Before running pending migrations, the server backs up the database to `cabinet.db.<UTC time>.m<newest migration it had>.bak`, such as `cabinet.db.20261129T031500Z.m0026.bak`, and keeps the three newest backups.
- A server that finds a database migrated past what it knows looks for the newest backup named after its own newest migration and made in the last hour. If there is one, it restores it, renames it `….bak.restored` so it's only used once, and starts. That's an update being undone, so almost nothing is lost. If there isn't one, it refuses to start and names the newest matching backup, if any, for restoring by hand.

So a rollback is just starting the previous container again. Versions from before this was built don't restore on their own, so automatic recovery after a migration works from the first version that has it.

## Manage

Manage → General gets an **Updates** card. Only admins see it, and the API is admin-only (`ADMIN_READS` has `/api/updates`).

- **The running version, when GitHub was last asked, and Check now.** Releases newer than this one are listed with their notes (the changelog section, shown as plain text) and a link to the release page. The newest one is open.
- **How to update, for this install:**
  - With the updater: **Update to X now**. It says how many streams are playing, since the restart stops them. While the update runs, the card polls and reloads the page once the server comes back as the new version.
  - Updater set up but unreachable, or unable to update: why.
  - The tag doesn't get the newest release (`2026.1` when `2026.2.0` is out), or is pinned: which tag to use instead.
  - Docker without the updater: `docker compose pull && docker compose up -d`, and a link here for adding the updater.
  - A release archive: a link to the release.
- **The last update's result** from the updater's status, with the failed version's logs.
- **Install updates on their own**, only with the updater, off by default. It runs in a two-hour window, starting at an hour of the admin's choice (default 03:00), in the server's time. The card shows the server's time, since a container is on UTC unless `TZ` is set. Every 10 minutes in the window, the server installs the newest release the tag gets, once nothing is playing or converting, unless that version failed before.
- An **Update** badge on General in the Manage sidebar while a newer release is out.

## Server API

| Endpoint | |
| --- | --- |
| `GET /api/updates` | Running version, install kind, whether checking is on, the last check and its error, newer releases with notes, the updater's status or why it can't be reached (`null` without one), the release Update now installs, the automatic-update setting, the server's time and how many streams are playing. |
| `POST /api/updates/check` | Asks GitHub now; answers as `GET`. |
| `POST /api/updates/install` | Has the updater update. `409` without an updater or when it refuses, `503` when it can't be reached. |
| `PUT /api/server-settings` | Takes `auto_update` (only with the updater) and `auto_update_hour` (0 to 23). |

## Settings

| Variable | |
| --- | --- |
| `CABINET_UPDATE_CHECK` | `false` turns off checking GitHub |
| `CABINET_UPDATER_SOCKET` | Both: the updater's socket, default `/run/cabinet-updater/updater.sock`, in the volume they share |
| `CABINET_UPDATER_IMAGE` | Updater only, the image it may update, default `ghcr.io/mediacabinet/mediacabinet` |
| `CABINET_UPDATE_URL` | Another address for GitHub's API, for tests |

## Not yet decided

- **Signed images.** cosign keyless signing in the release workflow, checked by the updater before switching, would protect against a compromised registry account.
- **Podman.** Its Docker-compatible socket probably works, but that's untested.
- **Unraid, TrueNAS and Synology** have their own update buttons, and recreate containers from their own templates. The updater would work there, but their UI wouldn't know about the change. For now, Manage shows them the Docker instructions.
- **Activity entries** for updates, saying who started one and how it went.
