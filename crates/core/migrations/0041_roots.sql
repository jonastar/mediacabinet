-- no-transaction
-- Roots: one read-only flag instead of a write policy, the library's own pointer
-- to where new items go instead of an import-target flag per root, and a layout
-- stored as two parts, each NULL when the root uses the library's
-- (docs/media-states.md, "Schema cleanup").
--
-- The table is rebuilt (a CHECK names write_policy), with foreign keys off as in
-- 0018, in one transaction that checks every key before it commits.

PRAGMA foreign_keys = OFF;

BEGIN;

ALTER TABLE library ADD COLUMN new_items_root_id INTEGER
    REFERENCES library_root (id) ON DELETE SET NULL;

UPDATE library SET new_items_root_id = (
    SELECT r.id FROM library_root r
    WHERE r.library_id = library.id AND r.is_import_target AND r.write_policy <> 'read_only'
);

CREATE TABLE library_root_new (
    id            INTEGER PRIMARY KEY,
    library_id    INTEGER NOT NULL REFERENCES library (id) ON DELETE RESTRICT,
    path          TEXT NOT NULL UNIQUE,
    -- Cabinet never writes here: no organising, imports or sidecars.
    read_only     INTEGER NOT NULL DEFAULT 0 CHECK (read_only IN (0, 1)),
    -- The layout up to and including the item folder, and below it ('' for no
    -- levels below). NULL uses the library's part; a read-only root stores both,
    -- since its files can't follow a changed layout.
    layout_top    TEXT,
    layout_file   TEXT,
    offline_since INTEGER,
    CHECK (NOT read_only OR (layout_top IS NOT NULL AND layout_file IS NOT NULL))
) STRICT;

-- Split each stored template after the level holding its item token, as
-- layout::inherit::split does. A part the root inherited becomes NULL.
INSERT INTO library_root_new (id, library_id, path, read_only, layout_top, layout_file, offline_since)
SELECT id, library_id, path, read_only,
       CASE WHEN inherit_top AND NOT read_only THEN NULL ELSE top END,
       CASE WHEN inherit_file AND NOT read_only THEN NULL ELSE file END,
       offline_since
FROM (
    SELECT r.*, r.write_policy = 'read_only' AS read_only,
           CASE
               WHEN pos = 0 THEN t
               WHEN instr(substr(t, pos), '/') = 0 THEN t
               ELSE substr(t, 1, pos + instr(substr(t, pos), '/') - 2)
           END AS top,
           CASE
               WHEN pos = 0 THEN ''
               WHEN instr(substr(t, pos), '/') = 0 THEN ''
               ELSE substr(t, pos + instr(substr(t, pos), '/'))
           END AS file
    FROM (
        SELECT r.*, trim(trim(r.layout_template), '/') AS t,
               instr(trim(trim(r.layout_template), '/'),
                     '{' || CASE l.kind WHEN 'tv' THEN 'series' WHEN 'movies' THEN 'movie' ELSE 'video' END)
                   AS pos
        FROM library_root r JOIN library l ON l.id = r.library_id
    ) r
);

DROP TABLE library_root;

ALTER TABLE library_root_new RENAME TO library_root;

CREATE UNIQUE INDEX library_root_library ON library_root (id, library_id);

CREATE TEMP TABLE migration_check (
    foreign_key_violations INTEGER CHECK (foreign_key_violations = 0)
);
INSERT INTO migration_check SELECT count(*) FROM pragma_foreign_key_check;
DROP TABLE migration_check;

COMMIT;

PRAGMA foreign_keys = ON;
