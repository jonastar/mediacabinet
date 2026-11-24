-- A layout per library that its folders follow or override
-- (docs/library-management.md).

-- NULL: the default of the library's kind.
ALTER TABLE library ADD COLUMN layout_template TEXT;

-- Whether a folder takes the part of the layout up to the item folder, and the
-- part below it, from its library. What's in layout_template for a part that is
-- inherited is ignored. Read-only folders never inherit: their files can't follow.
ALTER TABLE library_root ADD COLUMN inherit_top INTEGER NOT NULL DEFAULT 0
    CHECK (inherit_top IN (0, 1));
ALTER TABLE library_root ADD COLUMN inherit_file INTEGER NOT NULL DEFAULT 0
    CHECK (inherit_file IN (0, 1));

-- Libraries start with the layout of the folder new items go to. Folders with
-- the same one follow it; the rest keep their own as overrides.
UPDATE library SET layout_template = (
    SELECT r.layout_template FROM library_root r
    WHERE r.library_id = library.id AND r.write_policy <> 'read_only'
    ORDER BY r.is_import_target DESC, r.id LIMIT 1
) WHERE kind <> 'folders';

UPDATE library_root SET inherit_top = 1, inherit_file = 1
WHERE write_policy <> 'read_only'
  AND layout_template = (SELECT l.layout_template FROM library l WHERE l.id = library_id);
