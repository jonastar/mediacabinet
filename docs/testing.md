# Testing

`cargo test` and `pnpm test` need nothing running. Everything else can use the test server.

## Test server

```sh
scripts/test-server.mjs                   # until Ctrl-C
scripts/test-server.mjs -- <command>      # runs it against the server, then stops; its exit code
scripts/test-server.mjs --keep            # keeps the last run's database and files
scripts/test-server.mjs --no-web          # doesn't rebuild the web UI
scripts/test-server.mjs --record          # records missing TMDB responses
```

It generates the media (once, a minute or two), builds the web UI and the server, sets it up from `testing/settings.json`, starts it and waits until everything is scanned. Needs ffmpeg with x264, x265, SVT-AV1 and VP9, Node and pnpm.

- **Accounts:** `admin` and `viewer`, both with the password `cabinet-test`.
- **Ports:** 8521, and 8522 for the stand-in for TMDB. `CABINET_TEST_PORT` changes the first; the second follows. It stops rather than start if either is taken. It listens on this machine only unless `CABINET_TEST_HOST=0.0.0.0`, for phones and TVs; its password is public, so only on a network you trust.
- **Data:** all in `data-test/` (gitignored). `run/` (`run-<port>/` on another port) is made anew each time, with copies of the media, so tests may rename and delete. `run/server.log` and `run/tmdb.log` say what happened.
- **Apart from a real server:** `CABINET_*` variables and `.env` don't reach it, but for ffmpeg and hardware settings, and the TMDB key when recording. It shares `target/debug` and `web/dist` with a debug build run from the same checkout.

Commands get `CABINET_TEST_SERVER`, `CABINET_TEST_NAME` and `CABINET_TEST_PASSWORD`, which the Android `LiveServerTest` reads. For the web UI with hot reload: `CABINET_DEV_SERVER=http://127.0.0.1:8521 pnpm dev`.

## Media

- `scripts/make-fixtures.sh`: naming, layouts, editions, sidecars and junk. Tiny clips.
- `scripts/make-playback-media.sh`: ten-minute episodes with chapters for seeking and resuming, a file per codec, HDR format, audio and subtitle case, and a few real titles. Not covered, as ffmpeg can't make them: Dolby Vision, Atmos and picture subtitles.

## Metadata

`scripts/fake-tmdb.mjs` stands in for TMDB, so the real TMDB code runs without a network. Invented titles come from `crates/core/tests/data/catalog.json` and `testing/catalog.json`, where `airs_in_days` is relative to today. Real titles come from responses recorded in `testing/tmdb/`, which is committed, so no TMDB key is needed. The key itself is never recorded.

Images are placeholders with the title and kind written on them (`scripts/placeholder.mjs`), for real titles and people too. TMDB's artwork is neither recorded nor fetched. What has no image at TMDB has none here.

After adding a real title to the media, run `--record` with a TMDB key, open the pages that need more (people's are only fetched when opened), and commit the new files. A run lists what it has no recording for. To record everything again, remove `testing/tmdb/` first. The data is TMDB's: this product uses the TMDB API but is not endorsed or certified by TMDB.
