ALTER TABLE curriculum_proposals
    ADD COLUMN version BIGINT NOT NULL DEFAULT 0,
    ADD COLUMN creation_key TEXT,
    ADD UNIQUE (teacher_id, creation_key);

-- Approval copies the complete plan. Publication never reads the live proposal.
ALTER TABLE curricula
    ADD COLUMN plan JSONB,
    ADD COLUMN published_by_user_id BIGINT REFERENCES app_users(id),
    ADD COLUMN published_at TIMESTAMPTZ;

-- Keep feedback and the exact submission reviewed, even after resubmission.
CREATE TABLE curriculum_reviews (
    proposal_id BIGINT NOT NULL REFERENCES curriculum_proposals(id),
    version BIGINT NOT NULL,
    reviewer_id BIGINT NOT NULL REFERENCES app_users(id),
    decision TEXT NOT NULL CHECK (decision IN ('revision_requested', 'approved')),
    notes TEXT,
    submission JSONB NOT NULL,
    reviewed_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (proposal_id, version)
);
