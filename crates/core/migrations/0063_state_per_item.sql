-- The same states as in 0040 and 0052, found per item. Grouping every file link
-- first meant that asking about one item read the whole library's files, and the
-- home screen asks once per series.

DROP VIEW item_wanted;
DROP VIEW item_state;

-- Per episode and movie: presence, release, monitoring and quality.
--   presence: present | offline (had a file, it's missing) | absent
--   release: released | upcoming | unannounced (no date)
--   monitored: the item's own row; no row is not monitored
--   quality_profile_id: a movie's own, an episode's series'
--   best_height: the tallest video stream among present linked files
CREATE VIEW item_state AS
SELECT i.id AS item_id,
       i.kind,
       i.parent_id,
       CASE
           WHEN EXISTS (SELECT 1 FROM file_link l JOIN media_file f ON f.id = l.file_id
                        WHERE l.item_id = i.id AND f.status = 'present') THEN 'present'
           WHEN EXISTS (SELECT 1 FROM file_link l JOIN media_file f ON f.id = l.file_id
                        WHERE l.item_id = i.id AND f.status = 'missing') THEN 'offline'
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
       (SELECT max(s.height) FROM file_link l
        JOIN media_file f ON f.id = l.file_id
        JOIN media_stream s ON s.file_id = f.id AND s.kind = 'video'
        WHERE l.item_id = i.id AND f.status = 'present') AS best_height
FROM item i
LEFT JOIN monitor m ON m.item_id = i.id
LEFT JOIN monitor pm ON pm.item_id = i.parent_id
WHERE i.kind IN ('episode', 'movie');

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
