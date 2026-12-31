-- Plugins: separate programs that connect to the server (docs/plugins.md).
CREATE TABLE plugin (
    id                INTEGER PRIMARY KEY,
    -- The admin's name for it.
    name              TEXT NOT NULL,
    -- SHA-256 of its token, which is shown once.
    token_hash        TEXT NOT NULL UNIQUE,
    -- The token's first characters, to recognise it.
    token_prefix      TEXT NOT NULL,
    -- How it introduced itself last: version, capabilities, settings. Null
    -- until it has connected.
    hello             TEXT CHECK (hello IS NULL OR json_valid(hello)),
    -- Capabilities an admin approved, like ["fetcher"].
    approved          TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(approved)),
    -- Folders it may import from, as absolute paths.
    folders           TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(folders)),
    -- Its imports may remove the files they replace.
    may_replace       INTEGER NOT NULL DEFAULT 0 CHECK (may_replace IN (0, 1)),
    -- Setting values by key. Secrets too, readable: the plugin needs them back.
    settings          TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(settings)),
    created_at        INTEGER NOT NULL DEFAULT (unixepoch()),
    last_connected_at INTEGER
) STRICT;
