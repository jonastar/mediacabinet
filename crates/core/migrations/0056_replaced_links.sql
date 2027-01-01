-- An import replaced this file for this item, but the file stayed because it
-- also holds other episodes. It goes once those are replaced too.
ALTER TABLE file_link ADD COLUMN replaced INTEGER NOT NULL DEFAULT 0 CHECK (replaced IN (0, 1));
