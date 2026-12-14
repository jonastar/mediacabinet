-- Users have one role instead of two flags that could both be set; the sign-in
-- settings join the other server settings; ignored_folder becomes STRICT like
-- every other table (docs/media-states.md).

-- A user who was somehow both stays a guest: the account with less access.
ALTER TABLE app_user ADD COLUMN role TEXT NOT NULL DEFAULT 'user'
    CHECK (role IN ('admin', 'user', 'guest'));
UPDATE app_user SET role = CASE
    WHEN is_guest THEN 'guest'
    WHEN is_admin THEN 'admin'
    ELSE 'user'
END;
ALTER TABLE app_user DROP COLUMN is_admin;
ALTER TABLE app_user DROP COLUMN is_guest;

-- Whether people can sign in with a name and password.
ALTER TABLE server_setting ADD COLUMN password_sign_in INTEGER NOT NULL DEFAULT 1
    CHECK (password_sign_in IN (0, 1));
-- Whether the login page and apps offer "Continue as guest".
ALTER TABLE server_setting ADD COLUMN guest_access INTEGER NOT NULL DEFAULT 0
    CHECK (guest_access IN (0, 1));
UPDATE server_setting SET
    password_sign_in = (SELECT password_sign_in FROM auth_setting WHERE id = 1),
    guest_access = (SELECT guest_access FROM auth_setting WHERE id = 1)
WHERE EXISTS (SELECT 1 FROM auth_setting WHERE id = 1);
DROP TABLE auth_setting;

-- Nothing refers to ignored_folder, so it's rebuilt in place.
CREATE TABLE ignored_folder_new (
    id          INTEGER PRIMARY KEY,
    root_id     INTEGER NOT NULL REFERENCES library_root (id) ON DELETE CASCADE,
    folder_path TEXT NOT NULL,
    ignored_at  INTEGER NOT NULL DEFAULT (unixepoch()),
    UNIQUE (root_id, folder_path)
) STRICT;
INSERT INTO ignored_folder_new (id, root_id, folder_path, ignored_at)
    SELECT id, root_id, folder_path, ignored_at FROM ignored_folder;
DROP TABLE ignored_folder;
ALTER TABLE ignored_folder_new RENAME TO ignored_folder;
