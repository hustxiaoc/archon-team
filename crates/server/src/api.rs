use crate::{
    AppState,
    error::{ApiError, ApiResult},
    store,
};
use archon_team_contracts::*;
use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Extension, Path, Query, Request, State},
    http::{HeaderMap, StatusCode, header::CONTENT_TYPE},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{path::PathBuf, time::Duration};
use uuid::Uuid;

pub async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
    })
}

pub fn console_routes(state: AppState) -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/workflows",
            get(list_workflows).post(create_workflow),
        )
        .route(
            "/api/v1/workflows/{id}",
            get(get_workflow)
                .put(update_workflow)
                .delete(delete_workflow),
        )
        .route("/api/v1/runs", get(list_runs).post(create_run))
        .route("/api/v1/runs/{id}", get(get_run))
        .route("/api/v1/runs/{id}/workflow", get(get_run_workflow))
        .route("/api/v1/runs/{id}/cancel", post(cancel_run))
        .route("/api/v1/runs/{id}/events", get(list_events))
        .route("/api/v1/runs/{id}/artifacts", get(list_artifacts))
        .route(
            "/api/v1/runs/{id}/artifacts/{*path}",
            get(download_artifact),
        )
        .route("/api/v1/workers", get(list_workers))
        .route_layer(middleware::from_fn_with_state(state, console_auth))
}

pub fn worker_routes(state: AppState) -> Router<AppState> {
    let registration = Router::new()
        .route("/api/worker/v1/register", post(register_worker))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            enrollment_auth,
        ));
    let authenticated = Router::new()
        .route("/api/worker/v1/heartbeat", post(heartbeat))
        .route("/api/worker/v1/executions/claim", post(claim_execution))
        .route("/api/worker/v1/executions/{id}/started", post(mark_started))
        .route("/api/worker/v1/executions/{id}/lease", post(renew_lease))
        .route(
            "/api/worker/v1/executions/{id}/events:batch",
            post(append_events),
        )
        .route(
            "/api/worker/v1/executions/{id}/complete",
            post(complete_execution),
        )
        .route(
            "/api/worker/v1/executions/{id}/artifacts/{*path}",
            put(upload_artifact),
        )
        .route(
            "/api/worker/v1/executions/{id}/commands",
            get(pending_commands),
        )
        .route(
            "/api/worker/v1/executions/{id}/commands/{command_id}/ack",
            post(acknowledge_command),
        )
        .layer(DefaultBodyLimit::max(50 * 1024 * 1024))
        .route_layer(middleware::from_fn_with_state(state, worker_auth));
    registration.merge(authenticated)
}

async fn console_auth(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    if bearer_token(request.headers()) != Some(state.config.api_token.as_str()) {
        return Err(ApiError::unauthorized());
    }
    Ok(next.run(request).await)
}

async fn enrollment_auth(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    if bearer_token(request.headers()) != Some(state.config.enrollment_token.as_str()) {
        return Err(ApiError::unauthorized());
    }
    Ok(next.run(request).await)
}

#[derive(Clone)]
struct WorkerContext {
    id: Uuid,
}

async fn worker_auth(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let token = bearer_token(request.headers()).ok_or_else(ApiError::unauthorized)?;
    let worker_id = store::worker_id_for_token(&state.pool, &token_hash(token))
        .await?
        .ok_or_else(ApiError::unauthorized)?;
    request
        .extensions_mut()
        .insert(WorkerContext { id: worker_id });
    Ok(next.run(request).await)
}

fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(axum::http::header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
}

fn token_hash(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

async fn register_worker(
    State(state): State<AppState>,
    Json(request): Json<RegisterWorkerRequest>,
) -> ApiResult<Json<RegisterWorkerResponse>> {
    if request.name.trim().is_empty() || request.projects.is_empty() {
        return Err(ApiError::bad_request(
            "Worker name and at least one project binding are required",
        ));
    }
    if request.max_concurrency < 1 || request.max_concurrency > 32 {
        return Err(ApiError::bad_request(
            "max_concurrency must be between 1 and 32",
        ));
    }
    if request
        .projects
        .values()
        .any(|project| project.path.trim().is_empty())
    {
        return Err(ApiError::bad_request("Project paths cannot be empty"));
    }
    let worker_token = Uuid::new_v4().to_string() + &Uuid::new_v4().to_string();
    let worker_id =
        store::register_worker(&state.pool, &request, &token_hash(&worker_token)).await?;
    Ok(Json(RegisterWorkerResponse {
        worker_id,
        worker_token,
        heartbeat_interval_seconds: 10,
    }))
}

async fn heartbeat(
    State(state): State<AppState>,
    Extension(worker): Extension<WorkerContext>,
    Json(body): Json<HeartbeatRequest>,
) -> ApiResult<StatusCode> {
    let worker_id = worker.id;
    store::heartbeat(&state.pool, worker_id, &body).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_workers(State(state): State<AppState>) -> ApiResult<Json<Vec<WorkerSummary>>> {
    Ok(Json(store::list_workers(&state.pool).await?))
}

#[derive(Deserialize)]
struct WorkflowsQuery {
    project_id: Option<String>,
}

async fn list_workflows(
    State(state): State<AppState>,
    Query(query): Query<WorkflowsQuery>,
) -> ApiResult<Json<Vec<WorkflowSummary>>> {
    Ok(Json(
        store::list_workflows(&state.pool, query.project_id.as_deref()).await?,
    ))
}

async fn get_workflow(
    State(state): State<AppState>,
    Path(workflow_id): Path<Uuid>,
) -> ApiResult<Json<WorkflowDetail>> {
    Ok(Json(store::get_workflow(&state.pool, workflow_id).await?))
}

fn validate_workflow(
    project_id: &str,
    name: &str,
    description: &str,
    definition: &str,
) -> ApiResult<()> {
    let project_id = project_id.trim();
    let name = name.trim();
    if project_id.is_empty() || project_id.len() > 200 {
        return Err(ApiError::bad_request(
            "project_id is required and must not exceed 200 characters",
        ));
    }
    if name.is_empty()
        || name.len() > 100
        || !name.starts_with(|character: char| character.is_ascii_alphanumeric())
        || !name.ends_with(|character: char| character.is_ascii_alphanumeric())
        || !name.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.')
        })
    {
        return Err(ApiError::bad_request(
            "Workflow names must be 1-100 characters and contain only letters, numbers, dots, hyphens, or underscores",
        ));
    }
    if description.len() > 2000 {
        return Err(ApiError::bad_request(
            "Workflow descriptions must not exceed 2000 characters",
        ));
    }
    if definition.trim().is_empty() || definition.len() > 1024 * 1024 {
        return Err(ApiError::bad_request(
            "Workflow definitions must be non-empty and no larger than 1 MiB",
        ));
    }
    let parsed: serde_yaml::Value = serde_yaml::from_str(definition)
        .map_err(|error| ApiError::bad_request(format!("Invalid workflow YAML: {error}")))?;
    let mapping = parsed
        .as_mapping()
        .ok_or_else(|| ApiError::bad_request("Workflow YAML must contain a top-level mapping"))?;
    if let Some(declared_name) = mapping
        .get(serde_yaml::Value::String("name".to_string()))
        .and_then(serde_yaml::Value::as_str)
        && declared_name != name
    {
        return Err(ApiError::bad_request(
            "The workflow name must match the name field in its YAML definition",
        ));
    }
    Ok(())
}

async fn create_workflow(
    State(state): State<AppState>,
    Json(request): Json<CreateWorkflowRequest>,
) -> ApiResult<Json<WorkflowDetail>> {
    validate_workflow(
        &request.project_id,
        &request.name,
        &request.description,
        &request.definition,
    )?;
    Ok(Json(store::create_workflow(&state.pool, &request).await?))
}

async fn update_workflow(
    State(state): State<AppState>,
    Path(workflow_id): Path<Uuid>,
    Json(request): Json<UpdateWorkflowRequest>,
) -> ApiResult<Json<WorkflowDetail>> {
    if request.version < 1 {
        return Err(ApiError::bad_request("version must be positive"));
    }
    validate_workflow(
        &request.project_id,
        &request.name,
        &request.description,
        &request.definition,
    )?;
    Ok(Json(
        store::update_workflow(&state.pool, workflow_id, &request).await?,
    ))
}

async fn delete_workflow(
    State(state): State<AppState>,
    Path(workflow_id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    store::delete_workflow(&state.pool, workflow_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn create_run(
    State(state): State<AppState>,
    Json(request): Json<CreateRunRequest>,
) -> ApiResult<Json<RunSummary>> {
    if request.project_id.trim().is_empty()
        || request.message.trim().is_empty()
        || (request.workflow_id.is_none() && request.workflow_name.trim().is_empty())
    {
        return Err(ApiError::bad_request(
            "project_id, message, and either workflow_id or workflow_name are required",
        ));
    }
    Ok(Json(store::create_run(&state.pool, &request).await?))
}

async fn list_runs(State(state): State<AppState>) -> ApiResult<Json<Vec<RunSummary>>> {
    Ok(Json(store::list_runs(&state.pool).await?))
}

async fn get_run(
    State(state): State<AppState>,
    Path(run_id): Path<Uuid>,
) -> ApiResult<Json<RunSummary>> {
    Ok(Json(store::get_run(&state.pool, run_id).await?))
}

async fn get_run_workflow(
    State(state): State<AppState>,
    Path(run_id): Path<Uuid>,
) -> ApiResult<Json<RunWorkflowDefinition>> {
    Ok(Json(store::get_run_workflow(&state.pool, run_id).await?))
}

async fn cancel_run(
    State(state): State<AppState>,
    Path(run_id): Path<Uuid>,
) -> ApiResult<Json<RunSummary>> {
    Ok(Json(store::cancel_run(&state.pool, run_id).await?))
}

async fn claim_execution(
    State(state): State<AppState>,
    Extension(worker): Extension<WorkerContext>,
    Json(body): Json<ClaimRequest>,
) -> ApiResult<Json<ClaimResponse>> {
    let worker_id = worker.id;
    let wait_seconds = body.wait_seconds.min(30);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(wait_seconds);
    loop {
        if let Some(execution) = store::claim_execution(&state.pool, worker_id).await? {
            return Ok(Json(ClaimResponse {
                execution: Some(execution),
            }));
        }
        if tokio::time::Instant::now() >= deadline {
            return Ok(Json(ClaimResponse { execution: None }));
        }
        tokio::time::sleep(Duration::from_millis(750)).await;
    }
}

#[derive(Deserialize)]
struct ProofQuery {
    attempt: i32,
    fencing_token: i64,
}

impl From<ProofQuery> for ExecutionProof {
    fn from(value: ProofQuery) -> Self {
        Self {
            attempt: value.attempt,
            fencing_token: value.fencing_token,
        }
    }
}

async fn mark_started(
    State(state): State<AppState>,
    Path(execution_id): Path<Uuid>,
    Extension(worker): Extension<WorkerContext>,
    Json(body): Json<StartedRequest>,
) -> ApiResult<StatusCode> {
    let worker_id = worker.id;
    let access = store::verify_execution(&state.pool, execution_id, worker_id, &body.proof).await?;
    ensure_execution_active(&access.status)?;
    store::mark_started(&state.pool, execution_id, access.run_id, &body).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn renew_lease(
    State(state): State<AppState>,
    Path(execution_id): Path<Uuid>,
    Extension(worker): Extension<WorkerContext>,
    Json(body): Json<ExecutionProof>,
) -> ApiResult<Json<LeaseResponse>> {
    let worker_id = worker.id;
    let access = store::verify_execution(&state.pool, execution_id, worker_id, &body).await?;
    ensure_execution_active(&access.status)?;
    let lease_expires_at = store::renew_lease(&state.pool, execution_id, access.run_id).await?;
    Ok(Json(LeaseResponse { lease_expires_at }))
}

async fn append_events(
    State(state): State<AppState>,
    Path(execution_id): Path<Uuid>,
    Extension(worker): Extension<WorkerContext>,
    Json(body): Json<EventBatchRequest>,
) -> ApiResult<Json<EventBatchResponse>> {
    let worker_id = worker.id;
    if body.events.len() > 100 || body.events.iter().any(|event| event.sequence < 1) {
        return Err(ApiError::bad_request(
            "A batch must contain 1-100 events with positive sequences",
        ));
    }
    let access = store::verify_execution(&state.pool, execution_id, worker_id, &body.proof).await?;
    let acknowledged_sequence =
        store::append_events(&state.pool, execution_id, access.run_id, &body.events).await?;
    Ok(Json(EventBatchResponse {
        acknowledged_sequence,
    }))
}

async fn complete_execution(
    State(state): State<AppState>,
    Path(execution_id): Path<Uuid>,
    Extension(worker): Extension<WorkerContext>,
    Json(body): Json<CompleteRequest>,
) -> ApiResult<StatusCode> {
    let worker_id = worker.id;
    let access = store::verify_execution(&state.pool, execution_id, worker_id, &body.proof).await?;
    if is_terminal_execution(&access.status) {
        if access.status == body.status.as_str() {
            return Ok(StatusCode::NO_CONTENT);
        }
        return Err(ApiError::conflict("Execution is already terminal"));
    }
    store::complete_execution(&state.pool, execution_id, access.run_id, &body).await?;
    Ok(StatusCode::NO_CONTENT)
}

fn ensure_execution_active(status: &str) -> ApiResult<()> {
    if is_terminal_execution(status) {
        Err(ApiError::conflict("Execution is already terminal"))
    } else {
        Ok(())
    }
}

fn is_terminal_execution(status: &str) -> bool {
    matches!(status, "completed" | "failed" | "cancelled")
}

#[derive(Deserialize)]
struct EventsQuery {
    after: Option<i64>,
}

async fn list_events(
    State(state): State<AppState>,
    Path(run_id): Path<Uuid>,
    Query(query): Query<EventsQuery>,
) -> ApiResult<Json<Vec<RunEvent>>> {
    Ok(Json(
        store::list_events(&state.pool, run_id, query.after.unwrap_or(0)).await?,
    ))
}

async fn list_artifacts(
    State(state): State<AppState>,
    Path(run_id): Path<Uuid>,
) -> ApiResult<Json<Vec<ArtifactSummary>>> {
    Ok(Json(store::list_artifacts(&state.pool, run_id).await?))
}

fn safe_artifact_path(base: &std::path::Path, value: &str) -> ApiResult<PathBuf> {
    let relative = std::path::Path::new(value);
    if value.is_empty()
        || value.contains('\\')
        || relative.is_absolute()
        || relative
            .components()
            .any(|component| !matches!(component, std::path::Component::Normal(_)))
    {
        return Err(ApiError::bad_request("Invalid artifact path"));
    }
    Ok(base.join(relative))
}

async fn upload_artifact(
    State(state): State<AppState>,
    Path((execution_id, path)): Path<(Uuid, String)>,
    Query(query): Query<ProofQuery>,
    Extension(worker): Extension<WorkerContext>,
    body: Bytes,
) -> ApiResult<StatusCode> {
    let worker_id = worker.id;
    store::verify_execution(&state.pool, execution_id, worker_id, &query.into()).await?;
    let execution_dir = state.config.artifact_dir.join(execution_id.to_string());
    let destination = safe_artifact_path(&execution_dir, &path)?;
    if let Some(parent) = destination.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    tokio::fs::write(&destination, &body).await?;
    store::record_artifact(
        &state.pool,
        execution_id,
        &path,
        body.len() as i64,
        &hex::encode(Sha256::digest(&body)),
    )
    .await?;
    Ok(StatusCode::CREATED)
}

async fn download_artifact(
    State(state): State<AppState>,
    Path((run_id, path)): Path<(Uuid, String)>,
) -> ApiResult<Response> {
    let execution_id = store::latest_execution_id(&state.pool, run_id).await?;
    let execution_dir = state.config.artifact_dir.join(execution_id.to_string());
    let source = safe_artifact_path(&execution_dir, &path)?;
    let content = match tokio::fs::read(source).await {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(ApiError::not_found("Artifact not found"));
        }
        Err(error) => return Err(error.into()),
    };
    Ok(([(CONTENT_TYPE, "application/octet-stream")], content).into_response())
}

async fn pending_commands(
    State(state): State<AppState>,
    Path(execution_id): Path<Uuid>,
    Query(query): Query<ProofQuery>,
    Extension(worker): Extension<WorkerContext>,
) -> ApiResult<Json<Vec<WorkerCommand>>> {
    let worker_id = worker.id;
    store::verify_execution(&state.pool, execution_id, worker_id, &query.into()).await?;
    Ok(Json(
        store::pending_commands(&state.pool, execution_id).await?,
    ))
}

async fn acknowledge_command(
    State(state): State<AppState>,
    Path((execution_id, command_id)): Path<(Uuid, Uuid)>,
    Query(query): Query<ProofQuery>,
    Extension(worker): Extension<WorkerContext>,
    Json(body): Json<CommandAckRequest>,
) -> ApiResult<StatusCode> {
    let worker_id = worker.id;
    store::verify_execution(&state.pool, execution_id, worker_id, &query.into()).await?;
    store::acknowledge_command(&state.pool, execution_id, command_id, worker_id, &body).await?;
    Ok(StatusCode::NO_CONTENT)
}
