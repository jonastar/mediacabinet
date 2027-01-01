-- Reports on episodes that a tool gets together, such as a season in one
-- download, name the same group. The ID is the tool's own.
ALTER TABLE acquisition ADD COLUMN group_id TEXT;
ALTER TABLE acquisition ADD COLUMN group_title TEXT;
