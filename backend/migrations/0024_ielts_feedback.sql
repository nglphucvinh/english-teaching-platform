-- Draft rubrics and annotations live only in work_drafts. The immutable
-- returned snapshot belongs to the exact attempt or published paper submission.
ALTER TABLE assignment_attempts ADD COLUMN ielts_feedback JSONB
    CHECK (ielts_feedback IS NULL OR reviewed_at IS NOT NULL);
ALTER TABLE assessment_submissions ADD COLUMN ielts_feedback JSONB
    CHECK (ielts_feedback IS NULL OR graded_at IS NOT NULL);
