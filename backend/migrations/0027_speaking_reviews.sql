-- A recording brought by the teacher is never a submission made by a student.
CREATE TABLE speaking_reviews (
    file_id BIGINT PRIMARY KEY,
    course_id BIGINT NOT NULL,
    teacher_id BIGINT NOT NULL,
    student_id BIGINT NOT NULL,
    title TEXT NOT NULL,
    part TEXT NOT NULL CHECK (part IN ('1','2','3','mock')),
    questions JSONB NOT NULL,
    permission_requested BOOLEAN NOT NULL,
    allow_transcription BOOLEAN NOT NULL DEFAULT false,
    consent_version BIGINT NOT NULL DEFAULT 0,
    draft_started_at TIMESTAMPTZ,
    draft_generation BIGINT NOT NULL DEFAULT 0,
    draft_transcript TEXT,
    version BIGINT NOT NULL DEFAULT 0,
    saved_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    content JSONB,
    released JSONB,
    release_request JSONB,
    CHECK (NOT allow_transcription OR permission_requested),
    CHECK ((released IS NULL) = (release_request IS NULL)),
    FOREIGN KEY (course_id,teacher_id) REFERENCES courses(id,teacher_id),
    FOREIGN KEY (course_id,student_id) REFERENCES enrollments(course_id,student_id),
    FOREIGN KEY (file_id,course_id,teacher_id) REFERENCES assignment_files(id,course_id,resource_owner)
);
CREATE INDEX speaking_reviews_history ON speaking_reviews(course_id,student_id,file_id DESC);
