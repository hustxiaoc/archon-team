CREATE TABLE workflows (
    id UUID PRIMARY KEY,
    project_id TEXT NOT NULL,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    definition TEXT NOT NULL,
    version INTEGER NOT NULL DEFAULT 1 CHECK (version > 0),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE(project_id, name)
);

CREATE INDEX workflows_project_id_idx ON workflows(project_id);

ALTER TABLE runs
    ADD COLUMN workflow_id UUID REFERENCES workflows(id) ON DELETE SET NULL,
    ADD COLUMN workflow_version INTEGER,
    ADD COLUMN workflow_definition TEXT;
