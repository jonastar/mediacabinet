-- Updates (docs/updates.md): installing them on their own, and the newest
-- release already announced, so a restart doesn't announce it again.
ALTER TABLE server_setting ADD COLUMN auto_update INTEGER NOT NULL DEFAULT 0
    CHECK (auto_update IN (0, 1));
-- The hour, in the server's time, the two-hour window for them starts.
ALTER TABLE server_setting ADD COLUMN auto_update_hour INTEGER NOT NULL DEFAULT 3
    CHECK (auto_update_hour BETWEEN 0 AND 23);
ALTER TABLE server_setting ADD COLUMN update_announced TEXT;
