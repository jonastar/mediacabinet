-- Inboxes: a transfer setting, adding new titles, ignored files, what each
-- import did, and what a file waiting for a person is thought to be
-- (docs/library-management.md, "The inbox").

-- How the inbox hands files over: `hardlink` (copies across filesystems),
-- `copy` or `move`.
ALTER TABLE library ADD COLUMN inbox_transfer TEXT NOT NULL DEFAULT 'hardlink'
    CHECK (inbox_transfer IN ('hardlink', 'copy', 'move'));

-- Whether the inbox may add a series or movie that isn't in the library yet,
-- when the metadata provider is sure enough of it.
ALTER TABLE library ADD COLUMN inbox_adds INTEGER NOT NULL DEFAULT 1 CHECK (inbox_adds IN (0, 1));

-- Rebuilt for the new state; nothing refers to it.
CREATE TABLE inbox_file_new (
    id          INTEGER PRIMARY KEY,
    library_id  INTEGER NOT NULL REFERENCES library (id) ON DELETE CASCADE,
    path        TEXT NOT NULL,
    device_id   INTEGER,
    inode       INTEGER,
    size        INTEGER NOT NULL,
    mtime       INTEGER NOT NULL,
    -- `imported`; `attention` while it waits in the review queue; `ignored`
    -- when a person decided not to import it.
    state       TEXT NOT NULL CHECK (state IN ('imported', 'attention', 'ignored')),
    -- Why it waits, for people, and as a code: `unknown`, `unsure`, `episode`,
    -- `has_file`, `unreadable`, `short` or `failed`.
    reason      TEXT,
    issue       TEXT CHECK (issue IN ('unknown', 'unsure', 'episode', 'has_file', 'unreadable', 'short', 'failed')),
    -- The series or movie it's thought to be, and its episodes (a JSON array of
    -- item IDs), while it waits.
    item_id     INTEGER REFERENCES item (id) ON DELETE SET NULL,
    items       TEXT,
    -- The library file it became, while that's known.
    file_id     INTEGER REFERENCES media_file (id) ON DELETE SET NULL,
    -- What an import did: `hardlink`, `copy` or `move`, and the absolute path.
    transfer    TEXT CHECK (transfer IN ('hardlink', 'copy', 'move')),
    destination TEXT,
    seen_at     INTEGER NOT NULL DEFAULT (unixepoch()),
    UNIQUE (library_id, path),
    CHECK ((state = 'attention') = (issue IS NOT NULL))
) STRICT;

-- Files that needed attention are looked at again by the next manual check.
INSERT INTO inbox_file_new (id, library_id, path, device_id, inode, size, mtime, state, reason,
                            issue, file_id, seen_at)
SELECT id, library_id, path, device_id, inode, size, mtime, state, reason,
       CASE WHEN state = 'attention' THEN 'failed' END, file_id, seen_at
FROM inbox_file;

DROP TABLE inbox_file;

ALTER TABLE inbox_file_new RENAME TO inbox_file;

CREATE INDEX inbox_file_identity ON inbox_file (library_id, device_id, inode);

-- The metadata provider's closest results for a file nothing in the library
-- matched, best first, to choose from in the review queue.
CREATE TABLE inbox_candidate (
    id                INTEGER PRIMARY KEY,
    inbox_file_id     INTEGER NOT NULL REFERENCES inbox_file (id) ON DELETE CASCADE,
    provider          TEXT NOT NULL,
    provider_value    TEXT NOT NULL,
    provider_title    TEXT NOT NULL,
    provider_overview TEXT,
    confidence        REAL NOT NULL CHECK (confidence BETWEEN 0 AND 1),
    source            TEXT NOT NULL,
    reason            TEXT NOT NULL
) STRICT;

CREATE INDEX inbox_candidate_file ON inbox_candidate (inbox_file_id);
