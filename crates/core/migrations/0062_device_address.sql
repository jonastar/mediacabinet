-- Where a TV or app was last used from, to recognise it by in Account. Only
-- kept for devices: browsers aren't listed.
ALTER TABLE session ADD COLUMN last_address TEXT;
