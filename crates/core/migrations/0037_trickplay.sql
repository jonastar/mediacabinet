-- Preview frames for scrubbing (docs/trickplay.md), kept as sheets in
-- `trickplay/{file_id}/{n}.jpg` in the data directory. A row records what's on
-- disk, as `file_thumbnail` does: the file's size and mtime when it was done
-- show when it has changed.
CREATE TABLE file_trickplay (
    file_id     INTEGER PRIMARY KEY REFERENCES media_file (id) ON DELETE CASCADE,
    size        INTEGER NOT NULL,
    mtime       INTEGER NOT NULL,
    made_at     INTEGER NOT NULL DEFAULT (unixepoch()),
    -- The layout, when made: a frame every `interval_ms`, `width` × `height`
    -- each, `columns` × `rows` to a sheet, `frames` in all.
    interval_ms INTEGER,
    width       INTEGER,
    height      INTEGER,
    columns     INTEGER,
    rows        INTEGER,
    frames      INTEGER,
    -- Why none could be made. Scans leave these alone until the file changes;
    -- asking by hand tries them again.
    error       TEXT,
    CHECK ((error IS NULL) = (frames IS NOT NULL))
) STRICT;

-- Whether the keyframes were found by decoding (the trickplay pass) rather
-- than read from the container's index. The index leaves these alone when it
-- finds no index of its own.
ALTER TABLE media_keyframes ADD COLUMN decoded INTEGER NOT NULL DEFAULT 0
    CHECK (decoded IN (0, 1));

-- Make preview frames for scrubbing, in Manage → General.
ALTER TABLE server_setting ADD COLUMN trickplay INTEGER NOT NULL DEFAULT 1
    CHECK (trickplay IN (0, 1));
