-- Whether a file's keyframes aren't all IDR frames (open GOP), which some
-- players can't start playing at (docs/streaming.md, Open GOP).
ALTER TABLE media_keyframes ADD COLUMN open_gop INTEGER NOT NULL DEFAULT 0
    CHECK (open_gop IN (0, 1));

-- Probe every file again, to fill it in.
UPDATE media_file SET probed_at = NULL WHERE status = 'present' AND probe_error IS NULL;
