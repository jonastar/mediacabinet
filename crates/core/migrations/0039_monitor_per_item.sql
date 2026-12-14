-- Monitoring is stored per episode and movie, no longer inherited
-- (docs/media-states.md). A series has a mode instead, the rule for episodes
-- that don't have a row yet: `none`, `all` or `future`.

DROP VIEW item_wanted;
DROP VIEW item_state;

ALTER TABLE monitor ADD COLUMN mode TEXT CHECK (mode IN ('none', 'all', 'future'));

-- Every episode gets the value it had through inheritance. Episodes use their
-- series' quality profile, so theirs goes.
INSERT INTO monitor (item_id, monitored)
SELECT e.id, coalesce(m.monitored, pm.monitored, 0)
FROM item e
LEFT JOIN monitor m ON m.item_id = e.id
LEFT JOIN monitor pm ON pm.item_id = e.parent_id
WHERE e.kind = 'episode'
ON CONFLICT (item_id) DO UPDATE SET monitored = excluded.monitored, quality_profile_id = NULL;

-- A monitored series monitored its new episodes: mode `all`.
UPDATE monitor
SET mode = CASE WHEN monitored THEN 'all' ELSE 'none' END,
    monitored = NULL
WHERE item_id IN (SELECT id FROM item WHERE kind = 'series');

UPDATE monitor SET monitored = coalesce(monitored, 0)
WHERE item_id IN (SELECT id FROM item WHERE kind = 'movie');

-- Per episode and movie: availability, monitoring and quality.
--   availability: available | missing | not_acquired | upcoming | unknown
--   monitored: the item's own row; no row is not monitored
--   quality_profile_id: a movie's own, an episode's series'
--   best_height: the tallest video stream among present linked files
CREATE VIEW item_state AS
WITH files AS (
    SELECT l.item_id,
           sum(f.status = 'present') AS present,
           sum(f.status = 'missing') AS missing,
           max(CASE WHEN f.status = 'present' THEN (
               SELECT max(s.height) FROM media_stream s WHERE s.file_id = f.id AND s.kind = 'video'
           ) END) AS best_height
    FROM file_link l JOIN media_file f ON f.id = l.file_id
    GROUP BY l.item_id
)
SELECT i.id AS item_id,
       i.kind,
       i.parent_id,
       CASE
           WHEN coalesce(fi.present, 0) > 0 THEN 'available'
           WHEN coalesce(fi.missing, 0) > 0 THEN 'missing'
           WHEN i.airs_at IS NULL THEN 'unknown'
           WHEN i.airs_at > unixepoch() THEN 'upcoming'
           ELSE 'not_acquired'
       END AS availability,
       coalesce(m.monitored, 0) AS monitored,
       CASE i.kind WHEN 'movie' THEN m.quality_profile_id ELSE pm.quality_profile_id END
           AS quality_profile_id,
       fi.best_height
FROM item i
LEFT JOIN files fi ON fi.item_id = i.id
LEFT JOIN monitor m ON m.item_id = i.id
LEFT JOIN monitor pm ON pm.item_id = i.parent_id
WHERE i.kind IN ('episode', 'movie');

-- As in 0038.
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
