-- A fixed phase next to an external tool's free-text status, so the server can
-- reason about it: Overview counts failures, gaps skip episodes being fetched,
-- and Wanted can hide them (docs/media-states.md). NULL: shown, otherwise ignored.
ALTER TABLE item_status ADD COLUMN phase TEXT
    CHECK (phase IN ('queued', 'downloading', 'importing', 'failed'));

-- Statuses already reported in the well-known words get their phase.
UPDATE item_status SET phase = CASE lower(trim(status))
    WHEN 'searching' THEN 'queued'
    WHEN 'queued' THEN 'queued'
    WHEN 'downloading' THEN 'downloading'
    WHEN 'importing' THEN 'importing'
    WHEN 'failed' THEN 'failed'
END;

-- For counting what's in progress or failed across the library.
CREATE INDEX item_status_phase ON item_status (phase, expires_at) WHERE phase IS NOT NULL;
