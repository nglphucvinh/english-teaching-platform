-- Only released feedback and the signed-in student's own work are eligible.
WITH visible AS (
    SELECT c.id,c.title,c.status FROM courses c JOIN enrollments e ON e.course_id=c.id
    WHERE e.student_id=$1 AND e.status='active' AND c.status IN ('active','completed')
), homework AS (
    SELECT a.* FROM assignments a JOIN visible c ON c.id=a.course_id
    WHERE a.student_id IS NULL OR a.student_id=$1
), papers AS (
    SELECT a.id,a.course_id,a.paper->>'title' AS title FROM assessments a
    JOIN visible c ON c.id=a.course_id WHERE a.published_at IS NOT NULL
), released AS (
    SELECT a.course_id,a.id,a.title,false AS assessment,t.reviewed_at AS returned_at,t.feedback
    FROM homework a JOIN assignment_attempts t ON t.assignment_id=a.id
    WHERE t.student_id=$1 AND t.reviewed_at IS NOT NULL
    UNION ALL
    SELECT a.course_id,a.id,a.title,true,s.graded_at,s.feedback
    FROM papers a JOIN assessment_submissions s ON s.assessment_id=a.id
    WHERE s.student_id=$1 AND s.graded_at IS NOT NULL
    ORDER BY returned_at DESC,id DESC LIMIT 5
), activities AS (
    SELECT a.course_id,a.id,a.title,false AS assessment,a.due_at,
           COALESCE(last.revision_requested,false) AS correction,NULL::text AS feedback
    FROM homework a JOIN visible c ON c.id=a.course_id
    LEFT JOIN LATERAL (
        SELECT revision_requested FROM assignment_attempts
        WHERE assignment_id=a.id AND student_id=$1 ORDER BY attempt DESC LIMIT 1
    ) last ON true
    WHERE c.status='active' AND COALESCE(last.revision_requested,true)
    UNION ALL
    SELECT a.course_id,a.id,a.title,true,t.deadline,false,NULL
    FROM papers a JOIN visible c ON c.id=a.course_id
    LEFT JOIN assessment_starts t ON t.assessment_id=a.id AND t.student_id=$1
    WHERE c.status='active' AND (t.deadline IS NULL OR t.deadline>now())
      AND NOT EXISTS (SELECT FROM assessment_submissions s WHERE s.assessment_id=a.id AND s.student_id=$1)
    UNION ALL
    SELECT course_id,id,title,assessment,returned_at,false,left(feedback,160) FROM released
)
SELECT c.id AS course_id,c.title AS course,a.id AS item,a.title,a.assessment,
       extract(epoch FROM a.due_at)::bigint AS happened_at,a.correction,a.feedback
FROM activities a JOIN visible c ON c.id=a.course_id
ORDER BY (a.feedback IS NOT NULL), (a.feedback IS NULL AND a.assessment AND a.due_at IS NOT NULL) DESC,
         CASE WHEN a.feedback IS NULL THEN a.due_at END,
         a.due_at DESC,a.id
