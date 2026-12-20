-- Increment on administrative edits so reactivating an account never revives old tokens.
ALTER TABLE app_users ADD COLUMN session_version BIGINT NOT NULL DEFAULT 0;

INSERT INTO teacher_profiles (user_id)
SELECT id FROM app_users WHERE role = 'teacher' ON CONFLICT DO NOTHING;
INSERT INTO student_profiles (user_id)
SELECT id FROM app_users WHERE role = 'student' ON CONFLICT DO NOTHING;

CREATE TABLE account_audit (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    actor_id BIGINT NOT NULL REFERENCES app_users(id),
    target_id BIGINT NOT NULL REFERENCES app_users(id),
    action TEXT NOT NULL CHECK (action IN ('bootstrap', 'create', 'update')),
    previous_role TEXT,
    new_role TEXT NOT NULL,
    previously_active BOOLEAN,
    is_active BOOLEAN NOT NULL,
    email_changed BOOLEAN NOT NULL DEFAULT FALSE,
    display_name_changed BOOLEAN NOT NULL DEFAULT FALSE,
    occurred_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
