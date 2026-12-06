-- The first admin is shown a short setup (libraries, then the server's name and
-- address) until they finish or skip it. Servers already in use have no need.
ALTER TABLE server_setting ADD COLUMN onboarded INTEGER NOT NULL DEFAULT 0
    CHECK (onboarded IN (0, 1));

UPDATE server_setting SET onboarded = 1
WHERE EXISTS (SELECT 1 FROM app_user WHERE password_hash IS NOT NULL)
   OR EXISTS (SELECT 1 FROM library);
