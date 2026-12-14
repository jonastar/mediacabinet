-- item_status becomes acquisition: what an external tool (a downloader, a disc
-- ripper) is doing to get an item. The state is required and fixed; the free
-- text becomes an optional message (docs/media-states.md). No tool reports to
-- it yet, so it changes without keeping the old API.
CREATE TABLE acquisition (
    item_id    INTEGER NOT NULL REFERENCES item (id) ON DELETE CASCADE,
    -- The tool, like 'sonarr'.
    source     TEXT NOT NULL,
    state      TEXT NOT NULL
        CHECK (state IN ('queued', 'active', 'importing', 'complete', 'failed')),
    -- Shown in place of the state's own name, like "Ripping disc 2".
    message    TEXT,
    -- Like {"progress": 0.4, "eta_seconds": 540}.
    detail     TEXT CHECK (detail IS NULL OR json_valid(detail)),
    updated_at INTEGER NOT NULL DEFAULT (unixepoch()),
    -- Past it, the tool stopped reporting: the row is stale, not in progress.
    expires_at INTEGER NOT NULL,
    PRIMARY KEY (item_id, source)
) STRICT;

-- Rows without a phase were only ever shown, so they come over as active.
INSERT INTO acquisition (item_id, source, state, message, detail, updated_at, expires_at)
SELECT item_id, source,
       CASE coalesce(phase, 'downloading') WHEN 'downloading' THEN 'active' ELSE phase END,
       status, detail, updated_at, expires_at
FROM item_status;

DROP TABLE item_status;

-- For counting what's in progress or failed, and for clearing old rows.
CREATE INDEX acquisition_state ON acquisition (state, expires_at);
