-- Google accounts: the stable Google account ID, and no password unless one is set.
ALTER TABLE users ADD COLUMN google_sub VARCHAR(255) UNIQUE;
ALTER TABLE users ALTER COLUMN hash DROP NOT NULL;
ALTER TABLE users ALTER COLUMN salt DROP NOT NULL;
