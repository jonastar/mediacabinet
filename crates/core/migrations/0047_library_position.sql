-- The order libraries are listed in, which an admin chooses. New ones go last.
-- They were listed by name, so that's what they start with.
ALTER TABLE library ADD COLUMN position INTEGER NOT NULL DEFAULT 0;

UPDATE library SET position = ranked.position
FROM (SELECT id, row_number() OVER (ORDER BY name COLLATE NOCASE, id) AS position FROM library)
     AS ranked
WHERE ranked.id = library.id;
