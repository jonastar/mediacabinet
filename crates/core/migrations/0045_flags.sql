-- Problems people report with a movie or episode (docs/media-states.md, Flags).
-- A flag collects every report on one item until an admin resolves or
-- dismisses it; a report after that opens a new flag.
CREATE TABLE flag (
    id         INTEGER PRIMARY KEY,
    item_id    INTEGER NOT NULL REFERENCES item (id) ON DELETE CASCADE,
    state      TEXT NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'resolved', 'dismissed')),
    created_at INTEGER NOT NULL DEFAULT (unixepoch()),
    -- Set when it's resolved or dismissed, with who did it and their note.
    closed_at  INTEGER,
    closed_by  INTEGER REFERENCES app_user (id) ON DELETE SET NULL,
    close_note TEXT,
    CHECK ((state = 'open') = (closed_at IS NULL))
) STRICT;

-- One open flag per item.
CREATE UNIQUE INDEX flag_open_item ON flag (item_id) WHERE state = 'open';
CREATE INDEX flag_state ON flag (state, created_at);

CREATE TABLE flag_report (
    id               INTEGER PRIMARY KEY,
    flag_id          INTEGER NOT NULL REFERENCES flag (id) ON DELETE CASCADE,
    -- Kept when the user is deleted (guests are, routinely).
    user_id          INTEGER REFERENCES app_user (id) ON DELETE SET NULL,
    reason           TEXT NOT NULL
        CHECK (reason IN ('wont_play', 'wrong_match', 'audio_subs', 'wrong_details', 'other')),
    note             TEXT,
    -- The device or browser it was sent from.
    app              TEXT NOT NULL,
    -- The file being played, and where, when it was sent from the player.
    file_id          INTEGER REFERENCES media_file (id) ON DELETE SET NULL,
    position_seconds REAL CHECK (position_seconds IS NULL OR position_seconds >= 0),
    created_at       INTEGER NOT NULL DEFAULT (unixepoch())
) STRICT;

CREATE INDEX flag_report_flag ON flag_report (flag_id, created_at);
