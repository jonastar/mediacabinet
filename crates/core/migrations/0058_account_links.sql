-- Links an admin makes for someone to sign up, or to choose a new password
-- (docs/invites.md). One use each: using a link removes it. Only the token's
-- SHA-256 is kept.
CREATE TABLE account_link (
    id          INTEGER PRIMARY KEY,
    token_hash  TEXT NOT NULL UNIQUE,
    -- Whose password it sets; null for an invite. One of these per user.
    user_id     INTEGER UNIQUE REFERENCES app_user (id) ON DELETE CASCADE,
    -- The name suggested to whoever is invited; null for a password link.
    name        TEXT,
    created_by  INTEGER REFERENCES app_user (id) ON DELETE SET NULL,
    created_at  INTEGER NOT NULL DEFAULT (unixepoch()),
    expires_at  INTEGER NOT NULL,
    CHECK ((user_id IS NULL) <> (name IS NULL))
) STRICT;
CREATE INDEX account_link_created_by ON account_link (created_by);
