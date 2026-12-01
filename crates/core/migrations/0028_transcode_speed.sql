-- How fast this server converts video (docs/transcoding.md): a multiple of real
-- time per kind of source and quality preset, measured by the benchmark task.

CREATE TABLE transcode_speed (
    -- `2160p_hdr`, `2160p`, `1080p_hdr` or `1080p`.
    class       TEXT NOT NULL,
    -- A preset's id, as in `PRESETS`.
    preset      TEXT NOT NULL,
    speed       REAL NOT NULL CHECK (speed >= 0),
    -- What the speed depends on: ffmpeg's version, the encoder and the tone
    -- mapper. A row with another one is stale.
    fingerprint TEXT NOT NULL,
    -- The file it was measured on.
    file_id     INTEGER REFERENCES media_file (id) ON DELETE SET NULL,
    measured_at INTEGER NOT NULL DEFAULT (unixepoch()),
    PRIMARY KEY (class, preset)
) STRICT;
