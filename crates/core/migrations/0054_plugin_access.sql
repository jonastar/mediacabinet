-- Plugins aren't approved, or limited to folders, after all.
ALTER TABLE plugin DROP COLUMN approved;
ALTER TABLE plugin DROP COLUMN folders;
ALTER TABLE plugin DROP COLUMN may_replace;
