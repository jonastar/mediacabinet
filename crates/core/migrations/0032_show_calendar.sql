-- An admin can hide the calendar (and Home's week of airings) for everyone.
ALTER TABLE server_setting ADD COLUMN show_calendar INTEGER NOT NULL DEFAULT 1
    CHECK (show_calendar IN (0, 1));
