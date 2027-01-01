-- The file an item plays when it has several and nobody picks another. Without
-- one, it's the best: the tallest picture, then the largest file.
ALTER TABLE file_link ADD COLUMN preferred INTEGER NOT NULL DEFAULT 0 CHECK (preferred IN (0, 1));
CREATE UNIQUE INDEX file_link_preferred ON file_link (item_id) WHERE preferred = 1;
