mod archon;
mod client;
mod config;
mod identity;

use anyhow::{Context, Result, bail};
use archon::{ArchonCli, StartAcknowledgement};
use archon_team_contracts::*;
use chrono::Utc;
use client::TeamClient;
use config::Config;
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicI32, Ordering},
    },
    time::Duration,
};
use tokio::io::{AsyncBufReadExt, BufReader};

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();
    let config = Config::from_env()?;
    tokio::fs::create_dir_all(&config.data_dir).await?;
    tokio::fs::create_dir_all(&config.archon_home).await?;
    let archon = ArchonCli::new(
        config.archon_bin.clone(),
        config.archon_home.clone(),
        config.data_dir.join("workflow-sources"),
    );
    let identity_path = identity::default_path(&config.data_dir);
    let identity = match identity::load(&identity_path).await? {
        Some(identity) => identity,
        None => {
            let enrollment_token = config
                .enrollment_token
                .as_deref()
                .context("ARCHON_TEAM_ENROLLMENT_TOKEN is required for first registration")?;
            let response = TeamClient::register(
                &config.server_url,
                enrollment_token,
                &RegisterWorkerRequest {
                    name: config.worker_name.clone(),
                    projects: config.projects.clone(),
                    capabilities: WorkerCapabilities {
                        providers: config.providers.clone(),
                        commands: vec!["bash".to_string(), "git".to_string()],
                    },
                    archon_version: archon.version().await?,
                    max_concurrency: config.max_concurrency,
                },
            )
            .await?;
            identity::save(&identity_path, &response).await?
        }
    };
    let client = TeamClient::new(config.server_url.clone(), identity.token);
    let active = Arc::new(AtomicI32::new(0));
    let heartbeat_client = client.clone();
    let heartbeat_active = active.clone();
    let max_concurrency = config.max_concurrency;
    tokio::spawn(async move {
        loop {
            let running = heartbeat_active.load(Ordering::Relaxed);
            if let Err(error) = heartbeat_client
                .heartbeat(&HeartbeatRequest {
                    running_executions: Vec::new(),
                    available_slots: (max_concurrency - running).max(0),
                })
                .await
            {
                tracing::warn!(%error, "heartbeat failed");
            }
            tokio::time::sleep(Duration::from_secs(10)).await;
        }
    });

    tracing::info!(worker_id = %identity.worker_id, "Archon Team worker ready");
    loop {
        let claim = tokio::select! {
            result = client.claim(30) => result,
            _ = tokio::signal::ctrl_c() => {
                tracing::info!("worker shutdown requested");
                return Ok(());
            }
        };
        match claim {
            Ok(Some(job)) => {
                active.store(1, Ordering::Relaxed);
                let execution_id = job.execution_id;
                if let Err(error) = execute_job(&client, &archon, &job).await {
                    tracing::error!(%execution_id, %error, "execution did not report completion");
                }
                active.store(0, Ordering::Relaxed);
            }
            Ok(None) => {}
            Err(error) => {
                tracing::warn!(%error, "task claim failed");
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
        }
    }
}

async fn execute_job(client: &TeamClient, archon: &ArchonCli, job: &ExecutionJob) -> Result<()> {
    let workflow_source = match archon.stage_workflow(job).await {
        Ok(source) => source,
        Err(error) => {
            report_start_failure(client, job, &error.to_string()).await?;
            return Err(error);
        }
    };
    let result = execute_job_with_source(client, archon, job, workflow_source.as_deref()).await;
    if let Some(source) = workflow_source
        && let Err(error) = tokio::fs::remove_dir_all(&source).await
    {
        tracing::warn!(path = %source.display(), %error, "failed to remove staged workflow");
    }
    result
}

async fn execute_job_with_source(
    client: &TeamClient,
    archon: &ArchonCli,
    job: &ExecutionJob,
    workflow_source: Option<&Path>,
) -> Result<()> {
    if !Path::new(&job.project_path).is_dir() {
        report_start_failure(client, job, "Project path does not exist").await?;
        bail!("project path does not exist");
    }
    let acknowledgement = match archon.start(job, workflow_source).await {
        Ok(acknowledgement) => acknowledgement,
        Err(error) => {
            report_start_failure(client, job, &error.to_string()).await?;
            return Err(error);
        }
    };
    report_started(client, job, &acknowledgement).await?;
    stream_execution(client, archon, job, &acknowledgement.run_id).await?;
    let status = archon.status(&acknowledgement.run_id).await?;
    if !status.is_terminal() {
        bail!("Archon transcript closed while run status is {status}");
    }
    upload_artifacts(client, archon, job, &acknowledgement.run_id).await;
    client
        .complete(
            job.execution_id,
            &CompleteRequest {
                proof: proof(job),
                archon_run_id: Some(uuid::Uuid::parse_str(&acknowledgement.run_id)?),
                status,
                error: None,
            },
        )
        .await?;
    tracing::info!(execution_id = %job.execution_id, %status, "execution completed");
    Ok(())
}

async fn report_started(
    client: &TeamClient,
    job: &ExecutionJob,
    acknowledgement: &StartAcknowledgement,
) -> Result<()> {
    let archon_run_id = uuid::Uuid::parse_str(&acknowledgement.run_id)?;
    client
        .started(
            job.execution_id,
            &StartedRequest {
                proof: proof(job),
                archon_run_id,
                pid: None,
            },
        )
        .await?;
    tracing::info!(
        execution_id = %job.execution_id,
        archon_run_id = %acknowledgement.run_id,
        transcript = acknowledgement.transcript_path.as_deref().unwrap_or("unknown"),
        process_log = acknowledgement.log_path.as_deref().unwrap_or("unknown"),
        "Archon run started"
    );
    Ok(())
}

async fn report_start_failure(
    client: &TeamClient,
    job: &ExecutionJob,
    message: &str,
) -> Result<()> {
    client
        .complete(
            job.execution_id,
            &CompleteRequest {
                proof: proof(job),
                archon_run_id: None,
                status: RunStatus::Failed,
                error: Some(message.chars().take(2000).collect()),
            },
        )
        .await
}

async fn stream_execution(
    client: &TeamClient,
    archon: &ArchonCli,
    job: &ExecutionJob,
    run_id: &str,
) -> Result<()> {
    let mut child = archon.follow_logs(run_id).await?;
    let stdout = child
        .stdout
        .take()
        .context("Archon log stdout is unavailable")?;
    let mut lines = BufReader::new(stdout).lines();
    let mut sequence = 0_i64;
    let mut batch = Vec::new();
    let mut flush_interval = tokio::time::interval(Duration::from_millis(500));
    let mut lease_interval = tokio::time::interval(Duration::from_secs(15));
    let mut command_interval = tokio::time::interval(Duration::from_secs(2));
    loop {
        tokio::select! {
            line = lines.next_line() => {
                match line? {
                    Some(line) if line.trim().is_empty() => {}
                    Some(line) => {
                        sequence += 1;
                        let payload = serde_json::from_str(&line)
                            .unwrap_or_else(|_| serde_json::json!({"type": "raw", "content": line}));
                        batch.push(EventInput { sequence, payload, observed_at: Utc::now() });
                        if batch.len() >= 100 {
                            flush_events(client, job, &mut batch).await?;
                        }
                    }
                    None => break,
                }
            }
            _ = flush_interval.tick() => {
                if !batch.is_empty() {
                    flush_events(client, job, &mut batch).await?;
                }
            }
            _ = lease_interval.tick() => {
                if let Err(error) = client.renew_lease(job.execution_id, &proof(job)).await {
                    tracing::warn!(%error, "lease renewal failed");
                }
            }
            _ = command_interval.tick() => {
                if let Err(error) = process_commands(client, archon, job, run_id).await {
                    tracing::warn!(%error, "command poll failed");
                }
            }
        }
    }
    if !batch.is_empty() {
        flush_events(client, job, &mut batch).await?;
    }
    let status = child.wait().await?;
    if !status.success() {
        bail!("Archon log follower exited with {status}");
    }
    Ok(())
}

async fn flush_events(
    client: &TeamClient,
    job: &ExecutionJob,
    batch: &mut Vec<EventInput>,
) -> Result<()> {
    let request = EventBatchRequest {
        proof: proof(job),
        events: batch.clone(),
    };
    for attempt in 1..=3 {
        match client.send_events(job.execution_id, &request).await {
            Ok(acknowledged) => {
                tracing::debug!(acknowledged, "events acknowledged");
                batch.clear();
                return Ok(());
            }
            Err(error) if attempt < 3 => {
                tracing::warn!(%error, attempt, "event upload failed; retrying");
                tokio::time::sleep(Duration::from_secs(attempt)).await;
            }
            Err(error) => return Err(error),
        }
    }
    unreachable!()
}

async fn process_commands(
    client: &TeamClient,
    archon: &ArchonCli,
    job: &ExecutionJob,
    run_id: &str,
) -> Result<()> {
    for command in client.commands(job.execution_id, &proof(job)).await? {
        let result = match command.command_type.as_str() {
            "cancel" => archon.cancel(run_id).await,
            other => bail!("unsupported worker command: {other}"),
        };
        let (success, detail) = match result {
            Ok(()) => (true, None),
            Err(error) => (false, Some(error.to_string())),
        };
        client
            .acknowledge_command(
                job.execution_id,
                command.id,
                &proof(job),
                &CommandAckRequest { success, detail },
            )
            .await?;
        if !success {
            tracing::warn!(command_id = %command.id, "command failed");
        }
    }
    Ok(())
}

async fn upload_artifacts(
    client: &TeamClient,
    archon: &ArchonCli,
    job: &ExecutionJob,
    run_id: &str,
) {
    let result = async {
        let artifacts = archon.artifacts(run_id).await?;
        let artifacts_root = tokio::fs::canonicalize(&artifacts.artifacts_dir).await?;
        for artifact_path in artifacts.files {
            if artifact_path.starts_with(".archon/") {
                continue;
            }
            let path = archon.artifact_path(&artifacts_root, &artifact_path)?;
            let path = tokio::fs::canonicalize(path).await?;
            if !path.starts_with(&artifacts_root) {
                bail!("artifact resolves outside the run artifact directory");
            }
            if tokio::fs::metadata(&path).await?.len() > 50 * 1024 * 1024 {
                tracing::warn!(path = %artifact_path, "artifact exceeds the 50 MiB upload limit");
                continue;
            }
            let content = tokio::fs::read(path).await?;
            client
                .upload_artifact(job.execution_id, &proof(job), &artifact_path, content)
                .await?;
        }
        Ok::<(), anyhow::Error>(())
    }
    .await;
    if let Err(error) = result {
        tracing::error!(execution_id = %job.execution_id, %error, "artifact upload failed");
    }
}

fn proof(job: &ExecutionJob) -> ExecutionProof {
    ExecutionProof {
        attempt: job.attempt,
        fencing_token: job.fencing_token,
    }
}
