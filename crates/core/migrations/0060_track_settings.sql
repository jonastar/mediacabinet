-- The audio and subtitles a user last picked, for a library or for one title
-- (a movie, or a series for its episodes), which wins over its library. By
-- language, as track numbers differ between files. Nulls say nothing.
CREATE TABLE track_setting (
    id                INTEGER PRIMARY KEY,
    user_id           INTEGER NOT NULL REFERENCES app_user (id) ON DELETE CASCADE,
    library_id        INTEGER REFERENCES library (id) ON DELETE CASCADE,
    item_id           INTEGER REFERENCES item (id) ON DELETE CASCADE,
    audio_language    TEXT,
    subtitle_kind     TEXT CHECK (subtitle_kind IN ('off', 'full', 'forced', 'hearing_impaired')),
    -- Null for subtitles whose language isn't known.
    subtitle_language TEXT,
    CHECK ((library_id IS NULL) <> (item_id IS NULL))
) STRICT;

CREATE UNIQUE INDEX track_setting_library ON track_setting (user_id, library_id)
    WHERE library_id IS NOT NULL;
CREATE UNIQUE INDEX track_setting_item ON track_setting (user_id, item_id)
    WHERE item_id IS NOT NULL;
