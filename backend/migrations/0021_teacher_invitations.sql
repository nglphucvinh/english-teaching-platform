-- A pending teacher has no usable password. Issuing another link replaces the old one.
ALTER TABLE app_users
    ADD COLUMN invitation_hash BYTEA,
    ADD COLUMN invitation_expires_at TIMESTAMPTZ,
    ADD CONSTRAINT teacher_invitation CHECK (
        (invitation_hash IS NULL AND invitation_expires_at IS NULL)
        OR (invitation_hash IS NOT NULL AND invitation_expires_at IS NOT NULL
            AND role = 'teacher' AND is_active AND password_hash IS NULL)
    );

CREATE UNIQUE INDEX teacher_invitation_hash ON app_users (invitation_hash)
    WHERE invitation_hash IS NOT NULL;
