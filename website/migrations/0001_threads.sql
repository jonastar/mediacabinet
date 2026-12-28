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
    closed_at INTEGER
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
    -- Counts up over all messages, so a server can ask for what's new since the
    -- last it saw.
    revision INTEGER NOT NULL,
    -- The sender's own id for a reply, so sending it twice adds it once.
    sent_as TEXT,
    UNIQUE (thread, sent_as)
);
CREATE INDEX message_revision ON message (thread, revision);

-- Developers signed in to the inbox.
CREATE TABLE session (
    -- SHA-256 of the cookie together with the username and password, so
    -- changing either signs everyone out.
    hash BLOB PRIMARY KEY,
    expires_at INTEGER NOT NULL
);

CREATE TABLE revision (
    last INTEGER NOT NULL
);
INSERT INTO revision (last) VALUES (0);
