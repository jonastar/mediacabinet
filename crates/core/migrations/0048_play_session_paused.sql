-- Time paused, so that watch time is how long a session lasted without it.
-- Null for sessions from before this was recorded, whose watch time is estimated.
ALTER TABLE play_session ADD COLUMN paused_seconds INTEGER;

-- Whether the last report said it wasn't playing, so the time until the next is a pause.
ALTER TABLE play_session ADD COLUMN paused INTEGER NOT NULL DEFAULT 0 CHECK (paused IN (0, 1));
