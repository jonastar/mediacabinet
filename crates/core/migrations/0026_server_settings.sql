-- What an admin sets for the whole server in Manage → General. One row.
CREATE TABLE server_setting (
    id              INTEGER PRIMARY KEY CHECK (id = 1),
    -- What to call this server; NULL for "Media Cabinet".
    name            TEXT,
    -- The address people reach it at, like https://media.example.com; NULL to
    -- go by the address each request came to.
    public_url      TEXT,
    -- The banner at the top of the page for everyone signed in; NULL for none.
    motd            TEXT,
    motd_tone       TEXT NOT NULL DEFAULT 'info' CHECK (motd_tone IN ('info', 'warning')),
    -- When the banner last changed, so dismissing it lasts until it changes.
    motd_changed_at INTEGER
) STRICT;

INSERT INTO server_setting (id) VALUES (1);
