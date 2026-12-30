-- Titles people ask for (docs/media-states.md, Requests). A request drives
-- monitoring once it's approved. Whether it's available is computed, except for
-- one in someone's own words (`other`, for folder libraries): there's no provider
-- to look it up at and nothing says when it's here, so that's stored.
CREATE TABLE title_request (
    id               INTEGER PRIMARY KEY,
    kind             TEXT NOT NULL CHECK (kind IN ('series', 'movie', 'other')),
    -- Null for `other`.
    provider         TEXT,
    provider_id      TEXT,
    -- As the provider had them when it was asked for: it may not be in a library.
    title            TEXT NOT NULL,
    year             INTEGER,
    -- What of a series; null for the rest.
    scope            TEXT CHECK (scope IN ('all', 'future', 'season')),
    season           INTEGER,
    state            TEXT NOT NULL DEFAULT 'pending'
        CHECK (state IN ('pending', 'approved', 'declined', 'available')),
    -- What approving it added, or found in the library.
    item_id          INTEGER REFERENCES item (id) ON DELETE SET NULL,
    created_at       INTEGER NOT NULL DEFAULT (unixepoch()),
    decided_at       INTEGER,
    decided_by       INTEGER REFERENCES app_user (id) ON DELETE SET NULL,
    decline_reason   TEXT,
    -- The library it was asked for from, suggested when approving.
    asked_library_id INTEGER REFERENCES library (id) ON DELETE SET NULL,
    CHECK ((kind = 'series') = (scope IS NOT NULL)),
    CHECK ((scope IS 'season') = (season IS NOT NULL)),
    CHECK ((state = 'pending') = (decided_at IS NULL)),
    CHECK ((kind = 'other') = (provider IS NULL)),
    CHECK ((kind = 'other') = (provider_id IS NULL)),
    CHECK (state <> 'available' OR kind = 'other')
) STRICT;

-- One per title and scope; a declined one can be asked for again.
CREATE UNIQUE INDEX title_request_open ON title_request
    (provider, kind, provider_id, coalesce(scope, ''), coalesce(season, -1))
    WHERE state <> 'declined';
CREATE INDEX title_request_state ON title_request (state, created_at);
CREATE INDEX title_request_item ON title_request (item_id);

-- One vote per person; the first is whoever asked.
CREATE TABLE title_request_vote (
    id         INTEGER PRIMARY KEY,
    request_id INTEGER NOT NULL REFERENCES title_request (id) ON DELETE CASCADE,
    user_id    INTEGER NOT NULL REFERENCES app_user (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL DEFAULT (unixepoch()),
    UNIQUE (request_id, user_id)
) STRICT;
CREATE INDEX title_request_vote_user ON title_request_vote (user_id);

CREATE TABLE title_request_comment (
    id         INTEGER PRIMARY KEY,
    request_id INTEGER NOT NULL REFERENCES title_request (id) ON DELETE CASCADE,
    -- Kept when the user is deleted.
    user_id    INTEGER REFERENCES app_user (id) ON DELETE SET NULL,
    text       TEXT NOT NULL,
    created_at INTEGER NOT NULL DEFAULT (unixepoch()),
    -- Written by whoever asked. Only admins see who that is, so what they write
    -- mustn't name them either. Stored, as they may take back their vote later.
    asker      INTEGER NOT NULL DEFAULT 0 CHECK (asker IN (0, 1))
) STRICT;
CREATE INDEX title_request_comment_request ON title_request_comment (request_id);
CREATE INDEX title_request_comment_user ON title_request_comment (user_id);
