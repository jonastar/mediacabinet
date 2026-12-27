-- Feedback threads, and what was said in them. docs/feedback.md
CREATE TABLE thread (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    -- SHA-256 of the key the Media Cabinet server made for it; none from the website's form.
    key_hash BLOB UNIQUE,
    kind TEXT NOT NULL,
    title TEXT NOT NULL,
    email TEXT,
    details TEXT NOT NULL,
    state TEXT NOT NULL DEFAULT 'open',
    version TEXT,
    created_at INTEGER NOT NULL,
    closed_at INTEGER,
    issue INTEGER UNIQUE,
    -- GitHub's updated_at when we last changed the issue: older news about it is stale.
    issue_changed_at TEXT,
    -- The user replied after it was closed, and GitHub doesn't know yet.
    reopen INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE message (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    thread INTEGER NOT NULL REFERENCES thread(id) ON DELETE CASCADE,
    -- user, developer or status.
    author TEXT NOT NULL,
    text TEXT NOT NULL,
    -- For author = status: what it changed to.
    state TEXT,
    version TEXT,
    created_at INTEGER NOT NULL,
    -- Counts up over all messages, and again when one is edited, so a server
    -- can ask for what's new since the last it saw.
    revision INTEGER NOT NULL,
    -- The sender's own id for a reply, so sending it twice adds it once.
    sent_as TEXT,
    comment INTEGER UNIQUE,
    -- From the user, and not on GitHub yet.
    unfiled INTEGER NOT NULL DEFAULT 0,
    UNIQUE (thread, sent_as)
);
CREATE INDEX message_revision ON message (thread, revision);
CREATE INDEX message_unfiled ON message (thread) WHERE unfiled;

-- How far the sync has read, by name.
CREATE TABLE cursor (
    name TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE revision (
    last INTEGER NOT NULL
);
INSERT INTO revision (last) VALUES (0);
