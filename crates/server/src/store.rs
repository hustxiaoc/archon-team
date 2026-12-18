use crate::error::{ApiError, ApiResult};
use archon_team_contracts::*;
use chrono::{DateTime, Duration, Utc};
use serde_json::Value;
use sqlx::{FromRow, PgPool};
use std::{collections::BTreeMap, str::FromStr, time::Duration as StdDuration};
use uuid::Uuid;

const RUN_SELECT: &str = r#"
    SELECT r.id, r.project_id, r.workflow_name, r.workflow_id, r.workflow_version,
           r.message, r.inputs, r.status,
           r.worker_id, w.name AS worker_name, r.archon_run_id, r.error,
           r.created_at, r.started_at, r.completed_at
    FROM runs r
    LEFT JOIN workers w ON w.id = r.worker_id
"#;

#[derive(FromRow)]
struct RunRow {
    id: Uuid,
    project_id: String,
    workflow_name: String,
    workflow_id: Option<Uuid>,
    workflow_version: Option<i32>,
    message: String,
    inputs: Value,
    status: String,
    worker_id: Option<Uuid>,
    worker_name: Option<String>,
    archon_run_id: Option<Uuid>,
    error: Option<String>,
    created_at: DateTime<Utc>,
    started_at: Option<DateTime<Utc>>,
    completed_at: Option<DateTime<Utc>>,
}

impl RunRow {
    fn into_summary(self) -> ApiResult<RunSummary> {
        let inputs = serde_json::from_value(self.inputs).map_err(ApiError::internal)?;
        let status = RunStatus::from_str(&self.status).map_err(ApiError::internal)?;
        Ok(RunSummary {
            id: self.id,
            project_id: self.project_id,
            workflow_name: self.workflow_name,
            workflow_id: self.workflow_id,
            workflow_version: self.workflow_version,
            message: self.message,
            inputs,
            status,
            worker_id: self.worker_id,
            worker_name: self.worker_name,
            archon_run_id: self.archon_run_id,
            error: self.error,
            created_at: self.created_at,
            started_at: self.started_at,
            completed_at: self.completed_at,
        })
    }
}

pub async fn register_worker(
    pool: &PgPool,
    request: &RegisterWorkerRequest,
    token_hash: &str,
) -> ApiResult<Uuid> {
    let worker_id = Uuid::new_v4();
    let mut tx = pool.begin().await?;
    sqlx::query(
        "INSERT INTO workers (id, name, token_hash, archon_version, capabilities, max_concurrency, available_slots)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(worker_id)
    .bind(&request.name)
    .bind(token_hash)
    .bind(&request.archon_version)
    .bind(serde_json::to_value(&request.capabilities).map_err(ApiError::internal)?)
    .bind(request.max_concurrency)
    .bind(request.max_concurrency)
    .execute(&mut *tx)
    .await?;
    for (project_id, project) in &request.projects {
        sqlx::query(
            "INSERT INTO worker_projects (worker_id, project_id, local_path) VALUES ($1, $2, $3)",
        )
        .bind(worker_id)
        .bind(project_id)
        .bind(&project.path)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(worker_id)
}

pub async fn worker_id_for_token(pool: &PgPool, token_hash: &str) -> ApiResult<Option<Uuid>> {
    let worker_id = sqlx::query_scalar::<_, Uuid>("SELECT id FROM workers WHERE token_hash = $1")
        .bind(token_hash)
        .fetch_optional(pool)
        .await?;
    if let Some(worker_id) = worker_id {
        sqlx::query("UPDATE workers SET last_heartbeat_at = NOW() WHERE id = $1")
            .bind(worker_id)
            .execute(pool)
            .await?;
    }
    Ok(worker_id)
}

pub async fn heartbeat(
    pool: &PgPool,
    worker_id: Uuid,
    request: &HeartbeatRequest,
) -> ApiResult<()> {
    sqlx::query("UPDATE workers SET last_heartbeat_at = NOW(), available_slots = $2 WHERE id = $1")
        .bind(worker_id)
        .bind(request.available_slots)
        .execute(pool)
        .await?;
    Ok(())
}

#[derive(FromRow)]
struct WorkerRow {
    id: Uuid,
    name: String,
    archon_version: String,
    capabilities: Value,
    projects: Value,
    max_concurrency: i32,
    available_slots: i32,
    last_heartbeat_at: DateTime<Utc>,
}

pub async fn list_workers(pool: &PgPool) -> ApiResult<Vec<WorkerSummary>> {
    let rows = sqlx::query_as::<_, WorkerRow>(
        r#"SELECT w.id, w.name, w.archon_version, w.capabilities, w.max_concurrency,
                  w.available_slots, w.last_heartbeat_at,
                  COALESCE(jsonb_object_agg(wp.project_id, jsonb_build_object('path', wp.local_path))
                           FILTER (WHERE wp.project_id IS NOT NULL), '{}') AS projects
           FROM workers w
           LEFT JOIN worker_projects wp ON wp.worker_id = w.id
           GROUP BY w.id
           ORDER BY w.name"#,
    )
    .fetch_all(pool)
    .await?;
    rows.into_iter()
        .map(|row| {
            Ok(WorkerSummary {
                id: row.id,
                name: row.name,
                online: row.last_heartbeat_at > Utc::now() - Duration::seconds(45),
                archon_version: row.archon_version,
                capabilities: serde_json::from_value(row.capabilities)
                    .map_err(ApiError::internal)?,
                projects: serde_json::from_value(row.projects).map_err(ApiError::internal)?,
                max_concurrency: row.max_concurrency,
                available_slots: row.available_slots,
                last_heartbeat_at: row.last_heartbeat_at,
            })
        })
        .collect()
}

const WORKFLOW_SELECT: &str = r#"
    SELECT id, project_id, name, description, definition, version, created_at, updated_at
    FROM workflows
"#;

#[derive(FromRow)]
struct WorkflowRow {
    id: Uuid,
    project_id: String,
    name: String,
    description: String,
    definition: String,
    version: i32,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl WorkflowRow {
    fn summary(&self) -> WorkflowSummary {
        WorkflowSummary {
            id: self.id,
            project_id: self.project_id.clone(),
            name: self.name.clone(),
            description: self.description.clone(),
            version: self.version,
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }

    fn into_detail(self) -> WorkflowDetail {
        WorkflowDetail {
            id: self.id,
            project_id: self.project_id,
            name: self.name,
            description: self.description,
            definition: self.definition,
            version: self.version,
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }
}

fn workflow_write_error(error: sqlx::Error) -> ApiError {
    if error
        .as_database_error()
        .is_some_and(|error| error.is_unique_violation())
    {
        ApiError::conflict("A workflow with this name already exists in the project")
    } else {
        ApiError::internal(error)
    }
}

pub async fn list_workflows(
    pool: &PgPool,
    project_id: Option<&str>,
) -> ApiResult<Vec<WorkflowSummary>> {
    let rows = if let Some(project_id) = project_id {
        sqlx::query_as::<_, WorkflowRow>(&format!(
            "{WORKFLOW_SELECT} WHERE project_id = $1 ORDER BY name"
        ))
        .bind(project_id)
        .fetch_all(pool)
        .await?
    } else {
        sqlx::query_as::<_, WorkflowRow>(&format!("{WORKFLOW_SELECT} ORDER BY project_id, name"))
            .fetch_all(pool)
            .await?
    };
    Ok(rows.iter().map(WorkflowRow::summary).collect())
}

pub async fn get_workflow(pool: &PgPool, workflow_id: Uuid) -> ApiResult<WorkflowDetail> {
    sqlx::query_as::<_, WorkflowRow>(&format!("{WORKFLOW_SELECT} WHERE id = $1"))
        .bind(workflow_id)
        .fetch_optional(pool)
        .await?
        .map(WorkflowRow::into_detail)
        .ok_or_else(|| ApiError::not_found("Workflow not found"))
}

pub async fn create_workflow(
    pool: &PgPool,
    request: &CreateWorkflowRequest,
) -> ApiResult<WorkflowDetail> {
    let workflow_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO workflows (id, project_id, name, description, definition) VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(workflow_id)
    .bind(request.project_id.trim())
    .bind(request.name.trim())
    .bind(request.description.trim())
    .bind(&request.definition)
    .execute(pool)
    .await
    .map_err(workflow_write_error)?;
    get_workflow(pool, workflow_id).await
}

pub async fn update_workflow(
    pool: &PgPool,
    workflow_id: Uuid,
    request: &UpdateWorkflowRequest,
) -> ApiResult<WorkflowDetail> {
    let row = sqlx::query_as::<_, WorkflowRow>(
        r#"UPDATE workflows SET project_id = $2, name = $3, description = $4, definition = $5,
                  version = version + 1, updated_at = NOW()
           WHERE id = $1 AND version = $6
           RETURNING id, project_id, name, description, definition, version, created_at, updated_at"#,
    )
    .bind(workflow_id)
    .bind(request.project_id.trim())
    .bind(request.name.trim())
    .bind(request.description.trim())
    .bind(&request.definition)
    .bind(request.version)
    .fetch_optional(pool)
    .await
    .map_err(workflow_write_error)?;
    if let Some(row) = row {
        return Ok(row.into_detail());
    }
    if sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM workflows WHERE id = $1)")
        .bind(workflow_id)
        .fetch_one(pool)
        .await?
    {
        Err(ApiError::conflict(
            "The workflow changed after it was loaded; reload it before saving",
        ))
    } else {
        Err(ApiError::not_found("Workflow not found"))
    }
}

pub async fn delete_workflow(pool: &PgPool, workflow_id: Uuid) -> ApiResult<()> {
    let result = sqlx::query("DELETE FROM workflows WHERE id = $1")
        .bind(workflow_id)
        .execute(pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::not_found("Workflow not found"));
    }
    Ok(())
}

pub async fn create_run(pool: &PgPool, request: &CreateRunRequest) -> ApiResult<RunSummary> {
    let run_id = Uuid::new_v4();
    let workflow = match request.workflow_id {
        Some(workflow_id) => Some(get_workflow(pool, workflow_id).await?),
        None => None,
    };
    if let Some(workflow) = &workflow
        && workflow.project_id != request.project_id.trim()
    {
        return Err(ApiError::bad_request(
            "The selected workflow belongs to another project",
        ));
    }
    let workflow_name = workflow.as_ref().map_or_else(
        || request.workflow_name.trim().to_string(),
        |workflow| workflow.name.clone(),
    );
    sqlx::query(
        "INSERT INTO runs (id, project_id, workflow_name, workflow_id, workflow_version, workflow_definition, message, inputs, status)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'queued')",
    )
    .bind(run_id)
    .bind(request.project_id.trim())
    .bind(workflow_name)
    .bind(workflow.as_ref().map(|workflow| workflow.id))
    .bind(workflow.as_ref().map(|workflow| workflow.version))
    .bind(workflow.as_ref().map(|workflow| workflow.definition.clone()))
    .bind(&request.message)
    .bind(serde_json::to_value(&request.inputs).map_err(ApiError::internal)?)
    .execute(pool)
    .await?;
    get_run(pool, run_id).await
}

pub async fn get_run(pool: &PgPool, run_id: Uuid) -> ApiResult<RunSummary> {
    let row = sqlx::query_as::<_, RunRow>(&format!("{RUN_SELECT} WHERE r.id = $1"))
        .bind(run_id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| ApiError::not_found("Run not found"))?;
    row.into_summary()
}

pub async fn get_run_workflow(pool: &PgPool, run_id: Uuid) -> ApiResult<RunWorkflowDefinition> {
    let row = sqlx::query_as::<_, (String, Option<i32>, Option<String>)>(
        "SELECT workflow_name, workflow_version, workflow_definition FROM runs WHERE id = $1",
    )
    .bind(run_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| ApiError::not_found("Run not found"))?;
    Ok(RunWorkflowDefinition {
        workflow_name: row.0,
        workflow_version: row.1,
        definition: row.2,
    })
}

pub async fn list_runs(pool: &PgPool) -> ApiResult<Vec<RunSummary>> {
    let rows = sqlx::query_as::<_, RunRow>(&format!(
        "{RUN_SELECT} ORDER BY r.created_at DESC LIMIT 200"
    ))
    .fetch_all(pool)
    .await?;
    rows.into_iter().map(RunRow::into_summary).collect()
}

pub async fn claim_execution(pool: &PgPool, worker_id: Uuid) -> ApiResult<Option<ExecutionJob>> {
    let mut tx = pool.begin().await?;
    let capacity = sqlx::query_scalar::<_, i32>(
        "SELECT max_concurrency FROM workers WHERE id = $1 FOR UPDATE",
    )
    .bind(worker_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| ApiError::not_found("Worker not found"))?;
    let active = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM run_executions WHERE worker_id = $1 AND status IN ('claimed', 'running', 'cancelling', 'orphaned')",
    )
    .bind(worker_id)
    .fetch_one(&mut *tx)
    .await?;
    if active >= i64::from(capacity) {
        return Ok(None);
    }

    let row = sqlx::query_as::<_, RunRow>(&format!(
        r#"{RUN_SELECT}
           JOIN worker_projects wp ON wp.project_id = r.project_id
           WHERE wp.worker_id = $1 AND r.status = 'queued'
           ORDER BY r.created_at
           FOR UPDATE OF r SKIP LOCKED
           LIMIT 1"#
    ))
    .bind(worker_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        tx.commit().await?;
        return Ok(None);
    };
    let project_path = sqlx::query_scalar::<_, String>(
        "SELECT local_path FROM worker_projects WHERE worker_id = $1 AND project_id = $2",
    )
    .bind(worker_id)
    .bind(&row.project_id)
    .fetch_one(&mut *tx)
    .await?;
    let execution_id = Uuid::new_v4();
    let run_id = row.id;
    let project_id = row.project_id.clone();
    let workflow_name = row.workflow_name.clone();
    let definition = sqlx::query_scalar::<_, Option<String>>(
        "SELECT workflow_definition FROM runs WHERE id = $1",
    )
    .bind(run_id)
    .fetch_one(&mut *tx)
    .await?;
    let workflow = definition.map(|definition| WorkflowSnapshot {
        version: row.workflow_version.unwrap_or(1),
        definition,
    });
    let message = row.message.clone();
    let inputs: BTreeMap<String, Value> =
        serde_json::from_value(row.inputs.clone()).map_err(ApiError::internal)?;
    sqlx::query(
        "INSERT INTO run_executions
         (id, run_id, worker_id, project_path, attempt, fencing_token, status, lease_expires_at)
         VALUES ($1, $2, $3, $4, 1, 1, 'claimed', NOW() + INTERVAL '60 seconds')",
    )
    .bind(execution_id)
    .bind(run_id)
    .bind(worker_id)
    .bind(&project_path)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE runs SET status = 'claimed', worker_id = $2 WHERE id = $1")
        .bind(run_id)
        .bind(worker_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Some(ExecutionJob {
        execution_id,
        run_id,
        attempt: 1,
        fencing_token: 1,
        project_id,
        project_path,
        workflow_name,
        workflow,
        message,
        inputs,
        lease_seconds: 60,
    }))
}

pub struct ExecutionAccess {
    pub run_id: Uuid,
    pub status: String,
}

#[derive(FromRow)]
struct ExecutionAccessRow {
    run_id: Uuid,
    status: String,
}

pub async fn verify_execution(
    pool: &PgPool,
    execution_id: Uuid,
    worker_id: Uuid,
    proof: &ExecutionProof,
) -> ApiResult<ExecutionAccess> {
    let row = sqlx::query_as::<_, ExecutionAccessRow>(
        r#"SELECT e.run_id, e.status FROM run_executions e
           WHERE e.id = $1 AND e.worker_id = $2 AND e.attempt = $3 AND e.fencing_token = $4
             AND e.attempt = (SELECT MAX(e2.attempt) FROM run_executions e2 WHERE e2.run_id = e.run_id)"#,
    )
    .bind(execution_id)
    .bind(worker_id)
    .bind(proof.attempt)
    .bind(proof.fencing_token)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| ApiError::conflict("Execution proof is invalid or stale"))?;
    Ok(ExecutionAccess {
        run_id: row.run_id,
        status: row.status,
    })
}

pub async fn mark_started(
    pool: &PgPool,
    execution_id: Uuid,
    run_id: Uuid,
    request: &StartedRequest,
) -> ApiResult<()> {
    let mut tx = pool.begin().await?;
    let result = sqlx::query(
        "UPDATE run_executions SET status = 'running', pid = $2, lease_expires_at = NOW() + INTERVAL '60 seconds'
         WHERE id = $1 AND status IN ('claimed', 'running', 'orphaned')",
    )
    .bind(execution_id)
    .bind(request.pid.map(|pid| pid as i32))
    .execute(&mut *tx)
    .await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::conflict(
            "Execution cannot be started from its current state",
        ));
    }
    sqlx::query(
        "UPDATE runs SET status = 'running', archon_run_id = $2, started_at = COALESCE(started_at, NOW()), error = NULL WHERE id = $1",
    )
    .bind(run_id)
    .bind(request.archon_run_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn renew_lease(
    pool: &PgPool,
    execution_id: Uuid,
    run_id: Uuid,
) -> ApiResult<DateTime<Utc>> {
    let expires_at = Utc::now() + Duration::seconds(60);
    let mut tx = pool.begin().await?;
    let result = sqlx::query(
        "UPDATE run_executions SET status = 'running', lease_expires_at = $2
         WHERE id = $1 AND status IN ('claimed', 'running', 'cancelling', 'orphaned')",
    )
    .bind(execution_id)
    .bind(expires_at)
    .execute(&mut *tx)
    .await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::conflict("Execution lease cannot be renewed"));
    }
    sqlx::query(
        "UPDATE runs SET status = 'running' WHERE id = $1 AND status IN ('claimed', 'orphaned')",
    )
    .bind(run_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(expires_at)
}

pub async fn append_events(
    pool: &PgPool,
    execution_id: Uuid,
    run_id: Uuid,
    events: &[EventInput],
) -> ApiResult<i64> {
    let mut tx = pool.begin().await?;
    for event in events {
        let event_type = event
            .payload
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("unknown");
        sqlx::query(
            "INSERT INTO run_events (execution_id, sequence, event_type, payload, observed_at)
             VALUES ($1, $2, $3, $4, $5) ON CONFLICT (execution_id, sequence) DO NOTHING",
        )
        .bind(execution_id)
        .bind(event.sequence)
        .bind(event_type)
        .bind(&event.payload)
        .bind(event.observed_at)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query(
        "UPDATE runs SET status = 'running' WHERE id = $1 AND status IN ('claimed', 'orphaned')",
    )
    .bind(run_id)
    .execute(&mut *tx)
    .await?;
    let acknowledged = sqlx::query_scalar::<_, Option<i64>>(
        "SELECT MAX(sequence) FROM run_events WHERE execution_id = $1",
    )
    .bind(execution_id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(acknowledged.unwrap_or(0))
}

pub async fn complete_execution(
    pool: &PgPool,
    execution_id: Uuid,
    run_id: Uuid,
    request: &CompleteRequest,
) -> ApiResult<()> {
    if !request.status.is_terminal() {
        return Err(ApiError::bad_request("Completion status must be terminal"));
    }
    let mut tx = pool.begin().await?;
    let result = sqlx::query(
        "UPDATE run_executions SET status = $2, completed_at = COALESCE(completed_at, NOW())
         WHERE id = $1 AND status NOT IN ('completed', 'failed', 'cancelled')",
    )
    .bind(execution_id)
    .bind(request.status.as_str())
    .execute(&mut *tx)
    .await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::conflict("Execution is already terminal"));
    }
    sqlx::query(
        "UPDATE runs SET status = $2, archon_run_id = COALESCE($3, archon_run_id), error = $4,
                completed_at = COALESCE(completed_at, NOW())
         WHERE id = $1",
    )
    .bind(run_id)
    .bind(request.status.as_str())
    .bind(request.archon_run_id)
    .bind(&request.error)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE worker_commands SET status = 'resolved', acknowledged_at = COALESCE(acknowledged_at, NOW()) WHERE execution_id = $1 AND status = 'pending'")
        .bind(execution_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn list_events(pool: &PgPool, run_id: Uuid, after: i64) -> ApiResult<Vec<RunEvent>> {
    let rows = sqlx::query_as::<_, EventRow>(
        r#"SELECT e.sequence, e.event_type, e.payload, e.observed_at
           FROM run_events e
           JOIN run_executions x ON x.id = e.execution_id
           WHERE x.run_id = $1 AND e.sequence > $2
           ORDER BY e.sequence LIMIT 1000"#,
    )
    .bind(run_id)
    .bind(after)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| RunEvent {
            sequence: row.sequence,
            event_type: row.event_type,
            payload: row.payload,
            observed_at: row.observed_at,
        })
        .collect())
}

#[derive(FromRow)]
struct EventRow {
    sequence: i64,
    event_type: String,
    payload: Value,
    observed_at: DateTime<Utc>,
}

pub async fn latest_execution_id(pool: &PgPool, run_id: Uuid) -> ApiResult<Uuid> {
    sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM run_executions WHERE run_id = $1 ORDER BY attempt DESC LIMIT 1",
    )
    .bind(run_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| ApiError::not_found("Execution not found"))
}

pub async fn record_artifact(
    pool: &PgPool,
    execution_id: Uuid,
    path: &str,
    size: i64,
    sha256: &str,
) -> ApiResult<()> {
    sqlx::query(
        "INSERT INTO run_artifacts (execution_id, path, size, sha256) VALUES ($1, $2, $3, $4)
         ON CONFLICT (execution_id, path) DO UPDATE SET size = EXCLUDED.size, sha256 = EXCLUDED.sha256",
    )
    .bind(execution_id)
    .bind(path)
    .bind(size)
    .bind(sha256)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn list_artifacts(pool: &PgPool, run_id: Uuid) -> ApiResult<Vec<ArtifactSummary>> {
    let rows = sqlx::query_as::<_, ArtifactRow>(
        r#"SELECT path, size, sha256, created_at FROM run_artifacts
           WHERE execution_id = (SELECT id FROM run_executions WHERE run_id = $1 ORDER BY attempt DESC LIMIT 1)
           ORDER BY path"#,
    )
    .bind(run_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| ArtifactSummary {
            path: row.path,
            size: row.size,
            sha256: row.sha256,
            created_at: row.created_at,
        })
        .collect())
}

#[derive(FromRow)]
struct ArtifactRow {
    path: String,
    size: i64,
    sha256: String,
    created_at: DateTime<Utc>,
}

pub async fn cancel_run(pool: &PgPool, run_id: Uuid) -> ApiResult<RunSummary> {
    let mut tx = pool.begin().await?;
    let status =
        sqlx::query_scalar::<_, String>("SELECT status FROM runs WHERE id = $1 FOR UPDATE")
            .bind(run_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| ApiError::not_found("Run not found"))?;
    let status = RunStatus::from_str(&status).map_err(ApiError::internal)?;
    if status.is_terminal() {
        return Err(ApiError::conflict("Run is already terminal"));
    }
    if status == RunStatus::Orphaned {
        return Err(ApiError::conflict(
            "Execution ownership is unknown; inspect the worker before cancelling",
        ));
    }
    if status == RunStatus::Queued {
        sqlx::query("UPDATE runs SET status = 'cancelled', completed_at = NOW() WHERE id = $1")
            .bind(run_id)
            .execute(&mut *tx)
            .await?;
    } else if status != RunStatus::Cancelling {
        let execution_id = sqlx::query_scalar::<_, Uuid>(
            "SELECT id FROM run_executions WHERE run_id = $1 ORDER BY attempt DESC LIMIT 1",
        )
        .bind(run_id)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query("INSERT INTO worker_commands (id, execution_id, command_type) VALUES ($1, $2, 'cancel')")
            .bind(Uuid::new_v4())
            .bind(execution_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE runs SET status = 'cancelling' WHERE id = $1")
            .bind(run_id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    get_run(pool, run_id).await
}

pub async fn pending_commands(pool: &PgPool, execution_id: Uuid) -> ApiResult<Vec<WorkerCommand>> {
    let rows = sqlx::query_as::<_, CommandRow>(
        "SELECT id, execution_id, command_type, created_at FROM worker_commands WHERE execution_id = $1 AND status = 'pending' ORDER BY created_at",
    )
    .bind(execution_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| WorkerCommand {
            id: row.id,
            execution_id: row.execution_id,
            command_type: row.command_type,
            created_at: row.created_at,
        })
        .collect())
}

#[derive(FromRow)]
struct CommandRow {
    id: Uuid,
    execution_id: Uuid,
    command_type: String,
    created_at: DateTime<Utc>,
}

pub async fn acknowledge_command(
    pool: &PgPool,
    execution_id: Uuid,
    command_id: Uuid,
    worker_id: Uuid,
    request: &CommandAckRequest,
) -> ApiResult<()> {
    let stored_execution_id = sqlx::query_scalar::<_, Uuid>(
        "SELECT execution_id FROM worker_commands WHERE id = $1 AND status = 'pending'",
    )
    .bind(command_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| ApiError::not_found("Pending command not found"))?;
    if stored_execution_id != execution_id {
        return Err(ApiError::conflict("Command belongs to another execution"));
    }
    let owner = sqlx::query_scalar::<_, Uuid>("SELECT worker_id FROM run_executions WHERE id = $1")
        .bind(execution_id)
        .fetch_one(pool)
        .await?;
    if owner != worker_id {
        return Err(ApiError::conflict("Command belongs to another worker"));
    }
    sqlx::query(
        "UPDATE worker_commands SET status = $2, detail = $3, acknowledged_at = NOW() WHERE id = $1",
    )
    .bind(command_id)
    .bind(if request.success { "acknowledged" } else { "failed" })
    .bind(&request.detail)
    .execute(pool)
    .await?;
    if !request.success {
        sqlx::query(
            "UPDATE runs SET status = 'running', error = $2 WHERE id = (SELECT run_id FROM run_executions WHERE id = $1)",
        )
        .bind(execution_id)
        .bind(&request.detail)
        .execute(pool)
        .await?;
    }
    Ok(())
}

pub async fn orphan_stale_executions(pool: PgPool) {
    let mut interval = tokio::time::interval(StdDuration::from_secs(10));
    loop {
        interval.tick().await;
        let result = sqlx::query(
            r#"WITH stale AS (
                   SELECT e.id FROM run_executions e
                   WHERE e.status IN ('claimed', 'running', 'cancelling')
                     AND e.lease_expires_at < NOW() - INTERVAL '15 seconds'
                     AND e.attempt = (SELECT MAX(e2.attempt) FROM run_executions e2 WHERE e2.run_id = e.run_id)
                   FOR UPDATE
               ), marked AS (
                   UPDATE run_executions e SET status = 'orphaned' FROM stale
                   WHERE e.id = stale.id RETURNING e.run_id
               )
               UPDATE runs r SET status = 'orphaned' FROM marked
               WHERE r.id = marked.run_id AND r.status IN ('claimed', 'running', 'cancelling')"#,
        )
        .execute(&pool)
        .await;
        if let Err(error) = result {
            tracing::error!(%error, "failed to mark stale executions orphaned");
        }
    }
}
