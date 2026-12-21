-- Pending uploads count against the normal course budget. Linking a validated
-- file or reclaiming an expired reservation removes its session atomically.
CREATE TABLE lesson_uploads (
    object_key TEXT PRIMARY KEY REFERENCES material_cleanup(object_key) ON DELETE CASCADE,
    lesson_id BIGINT NOT NULL REFERENCES lessons(id) ON DELETE CASCADE,
    owner_id BIGINT NOT NULL REFERENCES app_users(id),
    version BIGINT NOT NULL,
    filename TEXT NOT NULL,
    upload_id TEXT NOT NULL,
    finishing BOOLEAN NOT NULL DEFAULT false
);
