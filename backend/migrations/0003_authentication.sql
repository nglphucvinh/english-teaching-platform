ALTER TABLE app_users
    ADD COLUMN password_hash TEXT,
    ADD COLUMN is_active BOOLEAN NOT NULL DEFAULT TRUE,
    ADD COLUMN last_login_at TIMESTAMPTZ;

CREATE INDEX app_users_active_idx ON app_users (is_active);

