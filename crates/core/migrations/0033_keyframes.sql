-- For full-length playlists of copied video (docs/streaming.md): where each
-- file's video can be cut, its frame rate, and where its timestamps start.
ALTER TABLE media_stream ADD COLUMN frame_rate REAL;
ALTER TABLE media_file ADD COLUMN start_seconds REAL;

-- The video's keyframes from the container's index (MKV Cues, MP4 stss), as
-- little-endian u32 milliseconds on the file's own timeline, rounded down,
-- the first at or after each whole second. No row: no usable index.
CREATE TABLE media_keyframes (
    file_id INTEGER PRIMARY KEY REFERENCES media_file (id) ON DELETE CASCADE,
    times   BLOB NOT NULL
) STRICT;

-- Probe every file again, to fill these in.
UPDATE media_file SET probed_at = NULL WHERE status = 'present' AND probe_error IS NULL;
