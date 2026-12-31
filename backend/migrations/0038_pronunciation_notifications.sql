ALTER TABLE inbox_preferences ADD COLUMN pronunciation BOOLEAN NOT NULL DEFAULT true;

-- NULL excludes checks completed before rollout. A new job on the same review
-- resets the flag. Toast delivery and Inbox read receipts are independent.
ALTER TABLE pronunciation_jobs ADD COLUMN announced BOOLEAN;
ALTER TABLE pronunciation_jobs ALTER COLUMN announced SET DEFAULT false;
UPDATE pronunciation_jobs SET announced=false WHERE finished_at IS NULL
    AND started_at > now() - interval '7 minutes';

-- Derive notifications from the latest job, including expired workers. Release,
-- deletion, replacement, and access changes invalidate the link automatically.
CREATE VIEW inbox_checks AS
SELECT r.teacher_id AS viewer, r.course_id, j.file_id AS review_id, j.id AS job_id,
       'pronunciation-' || j.id AS item, j.state, d.announced,
       CASE WHEN j.state='ready' THEN 'Pronunciation assessment ready'
            ELSE 'Pronunciation check failed' END || ' · ' || r.title AS label,
       COALESCE(j.finished_at,j.started_at + interval '7 minutes') AS occurred
FROM pronunciation_job_status j
JOIN pronunciation_jobs d ON d.id=j.id
JOIN speaking_reviews r ON r.file_id=j.file_id
JOIN app_users t ON t.id=r.teacher_id AND t.is_active AND t.role='teacher'
LEFT JOIN inbox_preferences p ON p.user_id=r.teacher_id
WHERE r.released IS NULL AND d.announced IS NOT NULL AND COALESCE(p.pronunciation,true)
  AND ((r.private_owner=r.teacher_id AND j.enrollment=0) OR EXISTS (
      SELECT 1 FROM courses c JOIN enrollments e ON e.course_id=c.id
      JOIN app_users s ON s.id=e.student_id
      WHERE c.id=r.course_id AND c.teacher_id=r.teacher_id AND c.status='active'
        AND e.student_id=r.student_id AND e.version=j.enrollment AND e.status='active' AND s.is_active
  ));

CREATE VIEW inbox_notifications AS
SELECT i.*, NULL::bigint AS review_id, NULL::bigint AS job_id,
       false AS failed, false AS announce
FROM inbox_items i
UNION ALL
SELECT viewer,course_id,item,label,occurred,NULL,review_id,job_id,state='failed',
       NOT announced AND occurred >= now() - interval '10 minutes'
FROM inbox_checks
WHERE state <> 'working' AND occurred >= now() - interval '30 days';
