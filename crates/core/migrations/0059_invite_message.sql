-- What the admin wrote to whoever is invited, shown on the page the link opens.
ALTER TABLE account_link ADD COLUMN message TEXT CHECK (message IS NULL OR user_id IS NULL);
