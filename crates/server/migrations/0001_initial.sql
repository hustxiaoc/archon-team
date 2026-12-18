CREATE TABLE workers (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    archon_version TEXT NOT NULL,
    capabilities JSONB NOT NULL,
    max_concurrency INTEGER NOT NULL CHECK (max_concurrency > 0),
    available_slots INTEGER NOT NULL DEFAULT 0,
    last_heartbeat_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE worker_projects (
    worker_id UUID NOT NULL REFERENCES workers(id) ON DELETE CASCADE,
    project_id TEXT NOT NULL,
    local_path TEXT NOT NULL,
    PRIMARY KEY (worker_id, project_id)
);

CREATE TABLE runs (
    id UUID PRIMARY KEY,
    project_id TEXT NOT NULL,
    workflow_name TEXT NOT NULL,
    message TEXT NOT NULL,
    inputs JSONB NOT NULL,
    status TEXT NOT NULL,
    worker_id UUID REFERENCES workers(id) ON DELETE SET NULL,
    archon_run_id UUID,
    error TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    started_at TIMESTAMPTZ,
    completed_at TIMESTAMPTZ
);

CREATE INDEX runs_created_at_idx ON runs(created_at DESC);
CREATE INDEX runs_status_idx ON runs(status);

CREATE TABLE run_executions (
    id UUID PRIMARY KEY,
    run_id UUID NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
    worker_id UUID NOT NULL REFERENCES workers(id) ON DELETE RESTRICT,
    project_path TEXT NOT NULL,
    attempt INTEGER NOT NULL,
    fencing_token BIGINT NOT NULL,
    status TEXT NOT NULL,
    pid INTEGER,
    lease_expires_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    completed_at TIMESTAMPTZ,
    UNIQUE(run_id, attempt)
);

CREATE INDEX run_executions_lease_idx ON run_executions(lease_expires_at);

CREATE TABLE run_events (
    execution_id UUID NOT NULL REFERENCES run_executions(id) ON DELETE CASCADE,
    sequence BIGINT NOT NULL,
    event_type TEXT NOT NULL,
    payload JSONB NOT NULL,
    observed_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (execution_id, sequence)
);

CREATE TABLE run_artifacts (
    execution_id UUID NOT NULL REFERENCES run_executions(id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    size BIGINT NOT NULL,
    sha256 TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (execution_id, path)
);

CREATE TABLE worker_commands (
    id UUID PRIMARY KEY,
    execution_id UUID NOT NULL REFERENCES run_executions(id) ON DELETE CASCADE,
    command_type TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',
    detail TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    acknowledged_at TIMESTAMPTZ
);

CREATE INDEX worker_commands_pending_idx ON worker_commands(execution_id, status);
