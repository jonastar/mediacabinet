-- How much later (or earlier, when negative) a user has a file's subtitles
-- shown, for ones timed to another release. Per track, as each has its own
-- timing: a stream of the file, or a file next to it. No row means no delay.
CREATE TABLE subtitle_delay (
    id           INTEGER PRIMARY KEY,
    user_id      INTEGER NOT NULL REFERENCES app_user (id) ON DELETE CASCADE,
    file_id      INTEGER NOT NULL REFERENCES media_file (id) ON DELETE CASCADE,
    stream_index INTEGER,
    sidecar_id   INTEGER REFERENCES sidecar (id) ON DELETE CASCADE,
    delay_ms     INTEGER NOT NULL CHECK (delay_ms <> 0),
    CHECK ((stream_index IS NULL) <> (sidecar_id IS NULL))
) STRICT;

CREATE UNIQUE INDEX subtitle_delay_stream ON subtitle_delay (user_id, file_id, stream_index)
    WHERE stream_index IS NOT NULL;
CREATE UNIQUE INDEX subtitle_delay_sidecar ON subtitle_delay (user_id, sidecar_id)
    WHERE sidecar_id IS NOT NULL;
CREATE INDEX subtitle_delay_file ON subtitle_delay (file_id);
CREATE INDEX subtitle_delay_sidecar_id ON subtitle_delay (sidecar_id);
