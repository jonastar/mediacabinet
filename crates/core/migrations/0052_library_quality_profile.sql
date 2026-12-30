-- The quality profile a library gives titles that are requested or added by hand.
-- Null for none, as in folder libraries, which monitor nothing. Titles already
-- there keep what they have.
ALTER TABLE library ADD COLUMN quality_profile_id INTEGER
    REFERENCES quality_profile (id) ON DELETE SET NULL;

UPDATE library SET quality_profile_id = (
    SELECT id FROM quality_profile WHERE cutoff_height = 1080 ORDER BY id LIMIT 1)
WHERE kind <> 'folders';

-- As in 0040, but a file whose resolution isn't known (not probed yet, or unreadable)
-- isn't an upgrade: with a default cutoff, every import would be one until it's probed.
DROP VIEW item_wanted;

-- Items that are wanted, and why:
--   offline: monitored, its files are missing (having had one, it's out)
--   absent: monitored, released, no files
--   upgrade: present, but known to be below the quality profile's cutoff
-- A series with a wanted playlist only wants that playlist's episodes.
CREATE VIEW item_wanted AS
SELECT st.item_id,
       st.kind,
       st.parent_id,
       st.presence,
       st.release,
       st.quality_profile_id,
       st.best_height,
       q.cutoff_height,
       CASE WHEN st.presence = 'present' THEN 'upgrade' ELSE st.presence END AS reason
FROM item_state st
LEFT JOIN quality_profile q ON q.id = st.quality_profile_id
LEFT JOIN series s ON s.item_id = st.parent_id
LEFT JOIN playlist wp ON wp.id = s.wanted_playlist_id
WHERE st.monitored
  AND (
      st.presence = 'offline'
      OR (st.presence = 'absent' AND st.release = 'released')
      -- Small allowance: 1080p releases are often 1040 or 800 lines tall (wide aspect ratios).
      OR (st.presence = 'present' AND q.cutoff_height IS NOT NULL
          AND st.best_height < q.cutoff_height * 0.7)
  )
  AND (
      wp.id IS NULL
      OR (wp.kind = 'manual' AND EXISTS (
          SELECT 1 FROM playlist_entry pe WHERE pe.playlist_id = wp.id AND pe.item_id = st.item_id))
      OR (wp.kind = 'smart'
          AND EXISTS (SELECT 1 FROM ordering_entry oe
                      WHERE oe.ordering_id = wp.base_ordering_id AND oe.item_id = st.item_id)
          AND NOT EXISTS (SELECT 1 FROM item_tag t, json_each(wp.rules, '$.exclude_tags') x
                          WHERE t.item_id = st.item_id AND t.tag = x.value))
  );
