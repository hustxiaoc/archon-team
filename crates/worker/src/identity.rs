use anyhow::{Context, Result};
use archon_team_contracts::RegisterWorkerResponse;
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct WorkerIdentity {
    pub worker_id: Uuid,
    pub token: String,
}

pub async fn load(path: &Path) -> Result<Option<WorkerIdentity>> {
    match tokio::fs::read(path).await {
        Ok(content) => {
            let stored: StoredIdentity = serde_json::from_slice(&content)?;
            Ok(Some(WorkerIdentity {
                worker_id: stored.worker_id,
                token: stored.worker_token,
            }))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

pub async fn save(path: &Path, response: &RegisterWorkerResponse) -> Result<WorkerIdentity> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let stored = StoredIdentity {
        worker_id: response.worker_id,
        worker_token: response.worker_token.clone(),
    };
    let content = serde_json::to_vec_pretty(&stored)?;
    let mut options = tokio::fs::OpenOptions::new();
    options.create(true).truncate(true).write(true);
    #[cfg(unix)]
    {
        options.mode(0o600);
    }
    let mut file = options
        .open(path)
        .await
        .context("failed to save worker identity")?;
    use tokio::io::AsyncWriteExt;
    file.write_all(&content).await?;
    Ok(WorkerIdentity {
        worker_id: response.worker_id,
        token: response.worker_token.clone(),
    })
}

#[derive(serde::Serialize, serde::Deserialize)]
struct StoredIdentity {
    worker_id: Uuid,
    worker_token: String,
}

pub fn default_path(data_dir: &Path) -> PathBuf {
    data_dir.join("worker.json")
}
