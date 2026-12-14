-- Availability splits into presence (do we have it?) and release (can it exist
-- yet?), so an early release can be present and upcoming (docs/media-states.md).
-- Wanted reasons become absent, offline and upgrade.

DROP VIEW item_wanted;
DROP VIEW item_state;

-- Per episode and movie: presence, release, monitoring and quality.
--   presence: present | offline (had a file, it's missing) | absent
--   release: released | upcoming | unannounced (no date)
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
           WHEN coalesce(fi.present, 0) > 0 THEN 'present'
           WHEN coalesce(fi.missing, 0) > 0 THEN 'offline'
           ELSE 'absent'
       END AS presence,
       CASE
           WHEN i.airs_at IS NULL THEN 'unannounced'
           WHEN i.airs_at > unixepoch() THEN 'upcoming'
           ELSE 'released'
       END AS release,
       coalesce(m.monitored, 0) AS monitored,
       CASE i.kind WHEN 'movie' THEN m.quality_profile_id ELSE pm.quality_profile_id END
           AS quality_profile_id,
       fi.best_height
FROM item i
LEFT JOIN files fi ON fi.item_id = i.id
LEFT JOIN monitor m ON m.item_id = i.id
LEFT JOIN monitor pm ON pm.item_id = i.parent_id
WHERE i.kind IN ('episode', 'movie');

-- Items that are wanted, and why:
--   offline: monitored, its files are missing (having had one, it's out)
--   absent: monitored, released, no files
--   upgrade: present, but below the quality profile's cutoff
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
