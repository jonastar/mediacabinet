-- Which version of the probe and of the index each file was last read with.
-- Raising PROBE_VERSION or INDEX_VERSION in code reads every file again, so a
-- new field no longer needs a migration that resets probed_at.
ALTER TABLE media_file ADD COLUMN probe_version INTEGER NOT NULL DEFAULT 0;
ALTER TABLE media_file ADD COLUMN index_version INTEGER NOT NULL DEFAULT 0;

-- What's been read already counts as version 1 of each. Files whose probe
-- found no keyframes are indexed again: that's quick.
UPDATE media_file SET probe_version = 1 WHERE probed_at IS NOT NULL;
UPDATE media_file SET index_version = 1
WHERE id IN (SELECT file_id FROM media_keyframes);
