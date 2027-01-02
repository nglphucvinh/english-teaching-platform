-- Only newly opted-in private Part 1 previews get an automatic follow-up.
-- The original plan is immutable for upload retries. The active clip can change.
ALTER TABLE speaking_reviews
    ADD COLUMN auto_plan JSONB,
    ADD COLUMN auto_clip INTEGER[],
    ADD COLUMN auto_generated JSONB,
    ADD COLUMN auto_stage TEXT CHECK (auto_stage IN
        ('select','azure','coaching','transcripts','overall','complete','protected')),
    ADD COLUMN auto_until TIMESTAMPTZ,
    ADD COLUMN auto_error INTEGER,
    ADD CHECK (auto_plan IS NULL OR
        (course_id IS NULL AND part='1' AND ai_mode='private' AND speech_provider='Groq')),
    ADD CHECK (auto_stage IS NULL OR auto_plan IS NOT NULL);

-- One Inbox item per generation. A worker lost after transcription leaves a
-- recoverable partial draft when its lease expires, never an implicit retry.
CREATE OR REPLACE VIEW inbox_previews AS
SELECT r.teacher_id AS viewer, r.course_id, r.file_id AS review_id,
       r.draft_generation AS preview_generation,
       'preview-' || r.file_id || '-' || r.draft_generation AS item,
       CASE WHEN r.auto_until > now() THEN 'working'
            WHEN r.auto_stage IN ('azure','coaching','transcripts','overall') THEN 'failed'
            WHEN r.ai_status='working' AND r.draft_started_at < now() - interval '4 minutes'
            THEN 'failed' ELSE r.ai_status END AS state,
       r.preview_announced AS announced,
       CASE WHEN r.auto_stage='select' THEN 'Transcript ready · Select learner audio'
            WHEN r.auto_stage='complete' THEN 'Ready for review'
            WHEN r.auto_stage='protected' THEN 'Review your saved comments'
            WHEN r.auto_stage IS NOT NULL THEN 'Partial draft · Review and retry'
            WHEN r.ai_status='ready' THEN 'Private preview ready'
            ELSE 'Private preview failed' END || ' · ' || r.title AS label,
       COALESCE(r.preview_finished_at,r.auto_until,r.draft_started_at + interval '4 minutes') AS occurred
FROM speaking_reviews r
JOIN app_users t ON t.id=r.teacher_id AND t.is_active AND t.role='teacher'
LEFT JOIN inbox_preferences p ON p.user_id=r.teacher_id
WHERE r.ai_mode='private' AND r.released IS NULL AND r.preview_enrollment IS NOT NULL
  AND r.ai_status IN ('working','ready','failed') AND COALESCE(p.private_previews,true)
  AND (r.private_owner=r.teacher_id OR EXISTS (
      SELECT 1 FROM courses c JOIN enrollments e ON e.course_id=c.id
      JOIN app_users s ON s.id=e.student_id
      WHERE c.id=r.course_id AND c.teacher_id=r.teacher_id AND c.status='active'
        AND e.student_id=r.student_id AND e.version=r.preview_enrollment AND e.status='active' AND s.is_active
  ));

CREATE OR REPLACE VIEW speaking_folder_status AS
SELECT f.id, f.teacher_id, f.name, f.revision, count(r.file_id) AS total,
    coalesce(bool_or(
        (r.ai_status='working' AND r.draft_started_at >= now()-interval '4 minutes')
        OR r.auto_until > now() OR r.az_sync_until > now() OR j.state='working' OR clips.generating
    ), false) AS busy,
    encode(sha256(convert_to(jsonb_build_array(f.id, f.revision,
        jsonb_agg(jsonb_build_array(r.file_id, r.folder_version, r.version,
            r.draft_generation, r.ai_status, r.az_tries, j.id, j.state, clips.revisions)
            ORDER BY r.file_id))::text, 'UTF8')), 'hex') AS stamp
FROM speaking_review_folders f
LEFT JOIN speaking_reviews r ON r.folder_id=f.id
LEFT JOIN pronunciation_job_status j ON j.file_id=r.file_id
LEFT JOIN LATERAL (
    SELECT bool_or(p.generating_until > now()) AS generating,
           jsonb_agg(jsonb_build_array(p.start_ms,p.end_ms,p.revision)
                     ORDER BY p.start_ms,p.end_ms) AS revisions
    FROM pronunciation_results p WHERE p.file_id=r.file_id
) clips ON true
GROUP BY f.id;
