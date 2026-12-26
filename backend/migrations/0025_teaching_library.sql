CREATE TABLE teaching_items (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    owner_id BIGINT NOT NULL REFERENCES app_users(id),
    creation_key TEXT NOT NULL,
    current_version BIGINT NOT NULL DEFAULT 1 CHECK (current_version > 0),
    UNIQUE (owner_id, creation_key)
);

-- Append-only snapshots. Editing creates a new revision even when returning to draft.
CREATE TABLE teaching_versions (
    item_id BIGINT NOT NULL REFERENCES teaching_items(id),
    version BIGINT NOT NULL CHECK (version > 0),
    published BOOLEAN NOT NULL,
    content JSONB NOT NULL CHECK ((content ? 'question') <> (content ? 'resource')),
    PRIMARY KEY (item_id, version)
);

CREATE TABLE lesson_resources (
    lesson_id BIGINT NOT NULL REFERENCES lessons(id) ON DELETE CASCADE,
    item_id BIGINT NOT NULL,
    version BIGINT NOT NULL,
    PRIMARY KEY (lesson_id, item_id),
    FOREIGN KEY (item_id, version) REFERENCES teaching_versions(item_id, version)
);
