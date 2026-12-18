# Archon Team

Archon Team is an independent control plane for running [Archon](https://github.com/coleam00/Archon) workflows on team members' machines. It builds on the official Archon CLI as the local execution engine without modifying Archon source code.

## Why Archon Team?

Archon provides the local workflow execution engine, while Archon Team gives a team one place to manage workflows, start runs, monitor execution, and review artifacts across multiple machines.

A shared control plane removes the need to coordinate runs on individual hosts or collect transcripts and artifacts manually. Workers claim runs over outbound connections, so execution hosts do not need inbound ports or direct access to the control-plane database. Source code and workflow execution remain on each worker, while the console provides centralized visibility into worker health, run status, detailed events, and historical workflow snapshots.

## Architecture

```text
React console
     |
     v
Rust control plane ---- PostgreSQL
     ^
     | HTTPS, worker-issued credentials
     |
Rust worker agent
     |
     | Local subprocess and JSONL
     v
Official Archon CLI ---- Local Archon home, transcript, and artifacts
```

The control plane owns team runs, worker registration, leases, events, commands, and artifacts. The worker actively claims work, so execution hosts do not need inbound ports or access to the control-plane database.

## Components

- `crates/contracts`: shared API types used by the server and worker.
- `crates/server`: Axum control plane with PostgreSQL persistence.
- `crates/worker`: worker agent that drives the official Archon CLI.
- `web`: React, TypeScript, Tailwind CSS, and shadcn-ui console.

## Implemented workflow

1. A worker registers with an enrollment token and receives a worker-specific credential.
2. The worker reports project bindings, capabilities, heartbeats, and available capacity.
3. A user creates a run in the console.
4. A bound worker atomically claims the run and receives an execution lease.
5. The worker starts Archon with `workflow run --detach --json`.
6. The worker follows `workflow logs --follow`, batches JSONL events, and uploads artifacts.
7. The worker reports the terminal status returned by `workflow get --json`.
8. The console displays run status, transcript events, artifacts, and worker health.

Cancellation is sent as a worker command. The control plane marks a run cancelled only after the local Archon CLI accepts cancellation and the run reaches a terminal state. Expired leases become `orphaned`; they are never treated as proof that the local process stopped.

## Prerequisites

- Rust 1.94 or newer
- Node.js 24 or newer and npm
- PostgreSQL 17 or a compatible PostgreSQL version
- Archon CLI 0.19.0 on each execution host
- A local Archon project containing `.archon/workflows`

## Local development

### 1. Configure the control plane

```bash
cp .env.example .env
```

Set a strong console token, enrollment token, and database URL. For a local-only database:

```bash
docker compose up -d postgres
```

Start the API:

```bash
cargo run -p archon-team-server
```

The health endpoint is `http://127.0.0.1:3200/health`.

### 2. Configure and start a worker

Create a worker environment file outside version control:

```bash
cp deploy/worker.env.example worker.env
```

Set the project ID and absolute local path in `ARCHON_TEAM_PROJECTS`. Use a dedicated `ARCHON_HOME` so the worker does not share state with interactive Archon usage.

Start the worker from the repository root:

```bash
set -a
source worker.env
set +a
cargo run -p archon-team-worker
```

The worker stores its credential in `ARCHON_TEAM_WORKER_DATA/worker.json` with mode `0600`. Delete that file and re-register to rotate an identity during development.

### 3. Start the console

```bash
cd web
npm install
npm run dev
```

Open `http://127.0.0.1:5173` and enter `ARCHON_TEAM_API_TOKEN`. Vite proxies API requests to port `3200`.

### 4. Manage workflows

Open **Workflows** to create, edit, and delete project-scoped Archon YAML definitions. Saving validates the YAML syntax and increments the definition version. The editor uses optimistic version checks to reject overwrites when another change was saved after the workflow was loaded.

Each run captures its selected definition and version. The worker writes that snapshot to an isolated source directory for the execution, leaving the project checkout's `.archon/workflows` directory untouched. Runs created from a project checkout continue to use its local workflow files.

The editor provides **Graph**, **YAML**, and **Split** views. The read-only graph uses automatic DAG layout, dependency edges, node details, and structural diagnostics for invalid YAML, duplicate IDs, missing dependencies, and cycles. Run details reuse the same graph with live node states from transcript events and always render the run's captured snapshot. Project-checkout runs without a managed snapshot remain available through the event view.

### 5. Run a workflow

Open **Workflow runs**, select a managed workflow or choose **Project checkout**, enter the run message and inputs, and select **Start run**. The run detail page updates while the worker reports events and artifacts.

## Docker Compose

Set the required variables in `.env`, then run:

```bash
docker compose up --build
```

The console is available at `http://localhost:8080`. The Compose deployment starts PostgreSQL, the control plane, and the console. Run workers separately on their execution hosts.

## Build and verification

```bash
cargo fmt --all -- --check
cargo check --workspace
cargo clippy --workspace -- -D warnings
cargo build --workspace

cd web
npm run typecheck
npm run build
```

For a real execution check, use a scratch PostgreSQL database and a disposable Archon home. Verify that the console run reaches `completed`, contains `workflow_start` and `workflow_complete` events, and exposes the expected artifact.

## Security model

- Console endpoints require `ARCHON_TEAM_API_TOKEN`.
- Worker registration requires `ARCHON_TEAM_ENROLLMENT_TOKEN`.
- Each registered worker receives a random bearer token; only its SHA-256 hash is stored.
- Execution writes require the worker identity, execution ID, attempt, and current fencing token.
- Artifact paths are validated on both worker and server.
- Use HTTPS in every non-local deployment and restrict enrollment-token distribution.

Logs and artifacts can contain sensitive source code or command output. Protect them with deployment-level access controls and retention policies.

## Current scope

This release is a runnable vertical slice. It uses a shared console token rather than per-user accounts and role-based access control. The worker executes one claimed job at a time, does not yet restore active claims after an agent restart, and does not automate approval-gate responses. Artifact storage uses the control-plane filesystem. These are the next implementation boundaries, not silent fallbacks.
