-- Each file's chapters, from the probe (docs/streaming.md, Chapters). Times
-- are on the file's timeline, as ffprobe gives them. Raising PROBE_VERSION
-- to 2 fills it in for files already probed.
CREATE TABLE media_chapter (
    file_id       INTEGER NOT NULL REFERENCES media_file (id) ON DELETE CASCADE,
    ordinal       INTEGER NOT NULL,
    start_seconds REAL NOT NULL,
    end_seconds   REAL NOT NULL,
    title         TEXT,
    PRIMARY KEY (file_id, ordinal)
) STRICT;
