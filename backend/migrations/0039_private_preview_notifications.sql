ALTER TABLE inbox_preferences ADD COLUMN private_previews BOOLEAN NOT NULL DEFAULT true;

-- Anchor each attempt to its original enrollment and finish time. Editing
-- a draft must not resurface the notification or extend its lifetime.
ALTER TABLE speaking_reviews
    ADD COLUMN preview_enrollment BIGINT,
    ADD COLUMN preview_finished_at TIMESTAMPTZ,
    ADD COLUMN preview_announced BOOLEAN NOT NULL DEFAULT false;

CREATE INDEX private_preview_inbox ON speaking_reviews(teacher_id, preview_finished_at)
    WHERE ai_mode='private' AND released IS NULL AND preview_enrollment IS NOT NULL;

CREATE VIEW inbox_previews AS
SELECT r.teacher_id AS viewer, r.course_id, r.file_id AS review_id,
       r.draft_generation AS preview_generation,
       'preview-' || r.file_id || '-' || r.draft_generation AS item,
       CASE WHEN r.ai_status='working' AND r.draft_started_at < now() - interval '4 minutes'
            THEN 'failed' ELSE r.ai_status END AS state,
       r.preview_announced AS announced,
       CASE WHEN r.ai_status='ready' THEN 'Private preview ready'
            ELSE 'Private preview failed' END || ' · ' || r.title AS label,
       COALESCE(r.preview_finished_at,r.draft_started_at + interval '4 minutes') AS occurred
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

CREATE OR REPLACE VIEW inbox_notifications AS
SELECT i.*, NULL::bigint AS review_id, NULL::bigint AS job_id,
       false AS failed, false AS announce, NULL::bigint AS preview_generation
FROM inbox_items i
UNION ALL
SELECT viewer,course_id,item,label,occurred,NULL,review_id,job_id,state='failed',
       NOT announced AND occurred >= now() - interval '10 minutes',NULL
FROM inbox_checks
WHERE state <> 'working' AND occurred >= now() - interval '30 days'
UNION ALL
SELECT viewer,course_id,item,label,occurred,NULL,review_id,NULL,state='failed',
       NOT announced AND occurred >= now() - interval '10 minutes',preview_generation
FROM inbox_previews
WHERE state <> 'working' AND occurred >= now() - interval '30 days';
