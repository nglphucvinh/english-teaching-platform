-- A stale removal must not cancel a later re-enrollment of the same student.
ALTER TABLE enrollments ADD COLUMN version BIGINT NOT NULL DEFAULT 0;

CREATE TABLE enrollment_audit (
    enrollment_id BIGINT NOT NULL REFERENCES enrollments(id),
    version BIGINT NOT NULL,
    actor_id BIGINT NOT NULL REFERENCES app_users(id),
    action TEXT NOT NULL CHECK (action IN ('enroll', 'remove')),
    occurred_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (enrollment_id, version)
);
