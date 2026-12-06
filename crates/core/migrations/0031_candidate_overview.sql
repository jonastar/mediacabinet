-- Folder candidates: the provider's overview, so a person can tell same-named results apart.
ALTER TABLE match_candidate ADD COLUMN provider_overview TEXT;
