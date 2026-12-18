use anyhow::{Context, Result, bail};
use archon_team_contracts::{ExecutionJob, RunStatus};
use serde::Deserialize;
use serde_json::Value;
use std::{
    path::{Component, Path, PathBuf},
    process::Stdio,
    str::FromStr,
};
use tokio::process::{Child, Command};

#[derive(Clone)]
pub struct ArchonCli {
    binary: String,
    home: PathBuf,
    workflow_source_dir: PathBuf,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartAcknowledgement {
    pub run_id: String,
    pub transcript_path: Option<String>,
    pub log_path: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ArtifactList {
    #[serde(rename = "artifactsDir")]
    pub artifacts_dir: PathBuf,
    pub files: Vec<String>,
}

impl ArchonCli {
    pub fn new(binary: String, home: PathBuf, workflow_source_dir: PathBuf) -> Self {
        Self {
            binary,
            home,
            workflow_source_dir,
        }
    }

    pub async fn stage_workflow(&self, job: &ExecutionJob) -> Result<Option<PathBuf>> {
        let Some(workflow) = &job.workflow else {
            return Ok(None);
        };
        let name = Path::new(&job.workflow_name);
        if name.components().count() != 1
            || !matches!(name.components().next(), Some(Component::Normal(_)))
        {
            bail!("managed workflow name is not a safe file name");
        }
        let source = self.workflow_source_dir.join(job.execution_id.to_string());
        let workflows = source.join(".archon").join("workflows");
        let project_archon = Path::new(&job.project_path).join(".archon");
        let staged_archon = source.join(".archon");
        tokio::task::spawn_blocking(move || {
            for directory in ["workflows", "commands", "scripts"] {
                copy_workflow_resources(
                    &project_archon.join(directory),
                    &staged_archon.join(directory),
                )?;
            }
            Ok::<(), std::io::Error>(())
        })
        .await
        .context("workflow resource copy task failed")??;
        tokio::fs::create_dir_all(&workflows).await?;
        tokio::fs::write(
            workflows.join(format!("{}.yaml", job.workflow_name)),
            &workflow.definition,
        )
        .await?;
        tracing::info!(
            execution_id = %job.execution_id,
            workflow = %job.workflow_name,
            version = workflow.version,
            "managed workflow staged"
        );
        Ok(Some(source))
    }

    pub async fn version(&self) -> Result<String> {
        let output = self.command().arg("--version").output().await?;
        if !output.status.success() {
            bail!("archon --version failed: {}", stderr(&output.stderr));
        }
        Ok(String::from_utf8_lossy(&output.stdout)
            .lines()
            .next()
            .unwrap_or("unknown")
            .to_string())
    }

    pub async fn start(
        &self,
        job: &ExecutionJob,
        workflow_source: Option<&Path>,
    ) -> Result<StartAcknowledgement> {
        let mut command = self.command();
        command
            .current_dir(&job.project_path)
            .arg("workflow")
            .arg("run")
            .arg(&job.workflow_name)
            .arg(&job.message)
            .arg("--workflow-source")
            .arg(workflow_source.unwrap_or_else(|| Path::new(&job.project_path)))
            .arg("--folder")
            .arg("--detach")
            .arg("--json");
        for (name, value) in &job.inputs {
            command
                .arg("--input")
                .arg(format!("{name}={}", input_value(value)));
        }
        let output = command
            .output()
            .await
            .context("failed to start Archon CLI")?;
        if !output.status.success() {
            bail!("Archon rejected the run: {}", stderr(&output.stderr));
        }
        serde_json::from_slice(&output.stdout).context("invalid Archon start acknowledgement")
    }

    pub async fn follow_logs(&self, run_id: &str) -> Result<Child> {
        self.command()
            .arg("workflow")
            .arg("logs")
            .arg(run_id)
            .arg("--follow")
            .stdout(Stdio::piped())
            .spawn()
            .context("failed to follow Archon transcript")
    }

    pub async fn status(&self, run_id: &str) -> Result<RunStatus> {
        let output = self
            .command()
            .arg("workflow")
            .arg("get")
            .arg(run_id)
            .arg("--json")
            .output()
            .await?;
        if !output.status.success() {
            bail!(
                "failed to read Archon run status: {}",
                stderr(&output.stderr)
            );
        }
        let value: Value = serde_json::from_slice(&output.stdout)?;
        let status = value
            .get("status")
            .and_then(Value::as_str)
            .context("Archon run status is missing")?;
        RunStatus::from_str(status).map_err(anyhow::Error::msg)
    }

    pub async fn artifacts(&self, run_id: &str) -> Result<ArtifactList> {
        let output = self
            .command()
            .arg("workflow")
            .arg("artifacts")
            .arg(run_id)
            .arg("--json")
            .output()
            .await?;
        if !output.status.success() {
            bail!(
                "failed to list Archon artifacts: {}",
                stderr(&output.stderr)
            );
        }
        serde_json::from_slice(&output.stdout).context("invalid Archon artifact list")
    }

    pub async fn cancel(&self, run_id: &str) -> Result<()> {
        let output = self
            .command()
            .arg("workflow")
            .arg("cancel")
            .arg(run_id)
            .arg("--json")
            .output()
            .await?;
        if output.status.success() {
            Ok(())
        } else {
            bail!("Archon cancel failed: {}", stderr(&output.stderr))
        }
    }

    pub fn artifact_path(&self, root: &Path, value: &str) -> Result<PathBuf> {
        let relative = Path::new(value);
        if relative.is_absolute()
            || value.contains('\\')
            || relative
                .components()
                .any(|part| !matches!(part, Component::Normal(_)))
        {
            bail!("unsafe artifact path reported by Archon");
        }
        Ok(root.join(relative))
    }

    fn command(&self) -> Command {
        let mut command = Command::new(&self.binary);
        command.env("ARCHON_HOME", &self.home);
        command
    }
}

fn copy_workflow_resources(source: &Path, destination: &Path) -> std::io::Result<()> {
    if !source.is_dir() {
        return Ok(());
    }
    std::fs::create_dir_all(destination)?;
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            continue;
        }
        let target = destination.join(entry.file_name());
        if file_type.is_dir() {
            copy_workflow_resources(&entry.path(), &target)?;
        } else if file_type.is_file() {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn input_value(value: &Value) -> String {
    match value {
        Value::String(value) => value.clone(),
        other => other.to_string(),
    }
}

fn stderr(value: &[u8]) -> String {
    let value = String::from_utf8_lossy(value);
    value.chars().take(2000).collect()
}
