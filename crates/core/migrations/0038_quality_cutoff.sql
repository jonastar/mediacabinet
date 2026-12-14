-- Quality profiles: the cutoff becomes a column instead of JSON with one key
-- (docs/media-states.md). Null means no cutoff: any file will do.

DROP VIEW item_wanted;

ALTER TABLE quality_profile ADD COLUMN cutoff_height INTEGER CHECK (cutoff_height > 0);

UPDATE quality_profile SET cutoff_height = CASE json_extract(rules, '$.cutoff')
    WHEN '2160p' THEN 2160
    WHEN '1440p' THEN 1440
    WHEN '1080p' THEN 1080
    WHEN '720p' THEN 720
    WHEN '576p' THEN 576
    WHEN '480p' THEN 480
END;

ALTER TABLE quality_profile DROP COLUMN rules;

-- As in 0009, reading the cutoff from its column.
CREATE VIEW item_wanted AS
SELECT st.item_id,
       st.kind,
       st.parent_id,
       st.availability,
       st.quality_profile_id,
       st.best_height,
       q.cutoff_height,
       CASE WHEN st.availability = 'available' THEN 'upgrade' ELSE st.availability END AS reason
FROM item_state st
LEFT JOIN quality_profile q ON q.id = st.quality_profile_id
LEFT JOIN series s ON s.item_id = st.parent_id
LEFT JOIN playlist wp ON wp.id = s.wanted_playlist_id
WHERE st.monitored
  AND (
      st.availability IN ('missing', 'not_acquired')
      -- Small allowance: 1080p releases are often 1040 or 800 lines tall (wide aspect ratios).
      OR (st.availability = 'available' AND q.cutoff_height IS NOT NULL
          AND coalesce(st.best_height, 0) < q.cutoff_height * 0.7)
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
