-- Keep pending counts in sync with the course lists. A fully auto-scored
-- assessment needs no marking. Follow-ups never count as pending submissions.
WITH owned AS (
    SELECT id,title FROM courses WHERE teacher_id=$1 AND status='active'
), work AS (
    SELECT a.course_id,a.id AS item,a.title,t.student_id,t.id AS submission,
           CASE WHEN t.attempt>1 THEN 'Correction' ELSE 'Assignment' END AS kind,
           ARRAY[CASE WHEN a.speaking THEN 'speaking' ELSE a.skill END] AS skills,
           t.submitted_at AS event_time
    FROM owned c JOIN assignment_attempts t ON t.course_id=c.id
    JOIN assignments a ON a.id=t.assignment_id
    WHERE t.reviewed_at IS NULL
    UNION ALL
    SELECT a.course_id,a.id,a.paper->>'title',s.student_id,s.id,'Assessment',
           ARRAY(SELECT DISTINCT q->>'skill' FROM jsonb_array_elements(a.paper->'questions') q ORDER BY 1),
           s.submitted_at
    FROM owned c JOIN assessment_submissions s ON s.course_id=c.id
    JOIN assessments a ON a.id=s.assessment_id
    WHERE s.score IS NULL AND a.published_at IS NOT NULL
    UNION ALL
    SELECT a.course_id,a.id,a.title,e.student_id,NULL,
           CASE WHEN last.revision_requested THEN 'Awaiting correction' ELSE 'Overdue' END,
           ARRAY[]::text[],COALESCE(last.reviewed_at,a.due_at)
    FROM owned c JOIN assignments a ON a.course_id=c.id
    JOIN enrollments e ON e.course_id=c.id AND e.status='active'
        AND (a.student_id IS NULL OR e.student_id=a.student_id)
    JOIN app_users student ON student.id=e.student_id AND student.is_active AND student.role='student'
    LEFT JOIN LATERAL (
        SELECT revision_requested,reviewed_at FROM assignment_attempts
        WHERE assignment_id=a.id AND student_id=e.student_id ORDER BY attempt DESC LIMIT 1
    ) last ON true
    WHERE last.revision_requested OR (last.revision_requested IS NULL AND a.due_at<now())
)
SELECT c.id AS course_id,c.title AS course,w.item,w.title,w.student_id,
       u.display_name || ' · ' || u.email AS student,w.submission,w.kind,w.skills,
       extract(epoch FROM event_time)::bigint AS happened_at
FROM work w JOIN owned c ON c.id=w.course_id JOIN app_users u ON u.id=w.student_id
ORDER BY event_time,w.kind,w.item,w.student_id
