-- Profile revisions are independent of the session version used for revocation.
ALTER TABLE teacher_profiles ADD COLUMN version BIGINT NOT NULL DEFAULT 0;
ALTER TABLE student_profiles ADD COLUMN version BIGINT NOT NULL DEFAULT 0;

-- Recovery runs under a database operator, outside any application session.
ALTER TABLE account_audit
    DROP CONSTRAINT account_audit_action_check,
    ALTER COLUMN actor_id DROP NOT NULL,
    ADD COLUMN operator_role TEXT,
    ADD CONSTRAINT account_audit_action_check CHECK (
        (action IN ('bootstrap', 'create', 'update') AND actor_id IS NOT NULL AND operator_role IS NULL)
        OR (action = 'admin_password_reset' AND actor_id IS NULL AND operator_role IS NOT NULL)
    );
