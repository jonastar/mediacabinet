-- Any title can be asked for in a folder library, not only one in someone's own
-- words. Nothing there says when it's here, so an admin marks it by hand:
-- `ready_at` does that for both, in place of the state `available`.
ALTER TABLE title_request ADD COLUMN folder_library_id INTEGER
    REFERENCES library (id) ON DELETE SET NULL;
ALTER TABLE title_request ADD COLUMN ready_at INTEGER;
UPDATE title_request SET folder_library_id = asked_library_id
WHERE kind = 'other' AND state IN ('approved', 'available');
UPDATE title_request SET state = 'approved', ready_at = decided_at WHERE state = 'available';
