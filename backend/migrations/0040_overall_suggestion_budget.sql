-- Provider reservations belong to the review, outside the teacher-editable draft.
ALTER TABLE speaking_reviews
    ADD COLUMN overall_day DATE,
    ADD COLUMN overall_requests INTEGER NOT NULL DEFAULT 0 CHECK (overall_requests >= 0);
