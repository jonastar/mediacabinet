-- Feedback to the developers of Media Cabinet, and what they answered
-- (docs/feedback.md). This is the server's own copy of each thread.
CREATE TABLE feedback (
    id         INTEGER PRIMARY KEY,
    -- Null once the user is deleted (guests are, routinely): it's still sent,
    -- and then deleted.
    user_id    INTEGER REFERENCES app_user (id) ON DELETE SET NULL,
    -- What the feedback API knows the thread by.
    key        TEXT NOT NULL UNIQUE,
    kind       TEXT NOT NULL CHECK (kind IN ('bug', 'idea', 'other')),
    title      TEXT NOT NULL,
    -- Versions and such, as JSON.
    details    TEXT NOT NULL,
    state      TEXT NOT NULL DEFAULT 'open'
        CHECK (state IN ('open', 'planned', 'in_progress', 'done', 'closed')),
    -- The release a finished one is in.
    version    TEXT,
    -- The highest revision seen from the API.
    revision   INTEGER NOT NULL DEFAULT 0,
    -- There's something from the developers the user hasn't seen.
    unread     INTEGER NOT NULL DEFAULT 0 CHECK (unread IN (0, 1)),
    -- Deleted on the API, so it takes no more replies.
    gone       INTEGER NOT NULL DEFAULT 0 CHECK (gone IN (0, 1)),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
) STRICT;
CREATE INDEX feedback_user ON feedback (user_id, updated_at);

CREATE TABLE feedback_message (
    id          INTEGER PRIMARY KEY,
    feedback_id INTEGER NOT NULL REFERENCES feedback (id) ON DELETE CASCADE,
    author      TEXT NOT NULL CHECK (author IN ('user', 'developer', 'status')),
    text        TEXT NOT NULL,
    -- For a change of status: what it became.
    state       TEXT,
    version     TEXT,
    created_at  INTEGER NOT NULL,
    -- The API's id for it, when it came from there.
    remote_id   INTEGER,
    -- For the user's own: whether the API has it.
    sent        INTEGER NOT NULL DEFAULT 1 CHECK (sent IN (0, 1)),
    UNIQUE (feedback_id, remote_id)
) STRICT;
CREATE INDEX feedback_message_unsent ON feedback_message (feedback_id) WHERE sent = 0;

ALTER TABLE server_setting ADD COLUMN feedback INTEGER NOT NULL DEFAULT 1 CHECK (feedback IN (0, 1));
