-- Standalone audio shares the upload queue, but cannot become course material.
ALTER TABLE material_cleanup ALTER COLUMN course_id DROP NOT NULL,
    ADD CHECK (course_id IS NOT NULL OR (uploader_id IS NOT NULL AND assignment_id IS NULL));

ALTER TABLE assignment_files ALTER COLUMN course_id DROP NOT NULL,
    ADD CHECK (course_id IS NOT NULL OR assignment_id IS NULL),
    ADD COLUMN private_owner BIGINT GENERATED ALWAYS AS
        (CASE WHEN course_id IS NULL THEN uploader_id END) STORED,
    ADD UNIQUE (id, private_owner);
CREATE UNIQUE INDEX teacher_audio_uploads ON assignment_files(uploader_id, upload_key)
    WHERE course_id IS NULL;

-- The original composite foreign keys still cover every course review.
-- This additional key binds a private review to its teacher's own private audio.
ALTER TABLE speaking_reviews
    ALTER COLUMN course_id DROP NOT NULL,
    ALTER COLUMN student_id DROP NOT NULL,
    ADD COLUMN private_owner BIGINT GENERATED ALWAYS AS
        (CASE WHEN course_id IS NULL THEN teacher_id END) STORED,
    ADD FOREIGN KEY (file_id, private_owner) REFERENCES assignment_files(id, private_owner),
    ADD CHECK ((course_id IS NULL) = (student_id IS NULL)),
    ADD CHECK (course_id IS NOT NULL OR
        (NOT permission_requested AND released IS NULL AND part <> 'mock'));
CREATE INDEX teacher_review_history ON speaking_reviews(teacher_id, file_id DESC)
    WHERE course_id IS NULL;
