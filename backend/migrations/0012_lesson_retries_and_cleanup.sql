ALTER TABLE lessons ADD COLUMN creation_key TEXT;
CREATE UNIQUE INDEX lesson_creation_keys ON lessons(course_id, creation_key);

-- Persist storage intent before writing bytes. Successful attachments consume
-- their reservation in the same transaction as inserting lesson_materials.
CREATE TABLE material_cleanup (
    object_key TEXT PRIMARY KEY,
    course_id BIGINT NOT NULL,
    size_bytes BIGINT NOT NULL,
    delete_after TIMESTAMPTZ NOT NULL,
    claimed BOOLEAN NOT NULL DEFAULT FALSE
);
CREATE INDEX material_cleanup_due ON material_cleanup(delete_after);
CREATE INDEX material_cleanup_course ON material_cleanup(course_id);
