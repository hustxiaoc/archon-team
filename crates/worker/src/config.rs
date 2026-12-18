use anyhow::{Context, Result, bail};
use archon_team_contracts::WorkerProject;
use std::{collections::BTreeMap, env, path::PathBuf};

#[derive(Debug, Clone)]
pub struct Config {
    pub server_url: String,
    pub enrollment_token: Option<String>,
    pub data_dir: PathBuf,
    pub worker_name: String,
    pub projects: BTreeMap<String, WorkerProject>,
    pub providers: Vec<String>,
    pub archon_home: PathBuf,
    pub archon_bin: String,
    pub max_concurrency: i32,
}

impl Config {
    pub fn from_env() -> Result<Self> {
        let server_url = env::var("ARCHON_TEAM_SERVER_URL")
            .context("ARCHON_TEAM_SERVER_URL is required")?
            .trim_end_matches('/')
            .to_string();
        let current_dir = env::current_dir().context("failed to resolve current directory")?;
        let data_dir = absolute_path(
            &current_dir,
            env::var_os("ARCHON_TEAM_WORKER_DATA")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("./worker-data")),
        );
        let projects = parse_projects(
            &env::var("ARCHON_TEAM_PROJECTS")
                .context("ARCHON_TEAM_PROJECTS is required, for example demo=/path/to/project")?,
        )?;
        let providers = env::var("ARCHON_TEAM_PROVIDERS")
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .collect();
        let archon_home = absolute_path(
            &current_dir,
            env::var_os("ARCHON_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| data_dir.join("archon-home")),
        );
        Ok(Self {
            server_url,
            enrollment_token: env::var("ARCHON_TEAM_ENROLLMENT_TOKEN").ok(),
            data_dir,
            worker_name: env::var("ARCHON_TEAM_WORKER_NAME").unwrap_or_else(|_| {
                hostname::get()
                    .map_or_else(|_| "worker".into(), |v| v.to_string_lossy().into_owned())
            }),
            projects,
            providers,
            archon_home,
            archon_bin: env::var("ARCHON_BIN").unwrap_or_else(|_| "archon".to_string()),
            max_concurrency: env::var("ARCHON_TEAM_MAX_CONCURRENCY")
                .unwrap_or_else(|_| "1".to_string())
                .parse()
                .context("ARCHON_TEAM_MAX_CONCURRENCY must be an integer")?,
        })
    }
}

fn absolute_path(current_dir: &std::path::Path, path: PathBuf) -> PathBuf {
    if path.is_absolute() {
        path
    } else {
        current_dir.join(path)
    }
}

fn parse_projects(value: &str) -> Result<BTreeMap<String, WorkerProject>> {
    let mut projects = BTreeMap::new();
    for binding in value.split(',').map(str::trim).filter(|v| !v.is_empty()) {
        let Some((project_id, path)) = binding.split_once('=') else {
            bail!("Invalid project binding: {binding}");
        };
        if project_id.trim().is_empty() || path.trim().is_empty() {
            bail!("Invalid project binding: {binding}");
        }
        projects.insert(
            project_id.trim().to_string(),
            WorkerProject {
                path: path.trim().to_string(),
            },
        );
    }
    if projects.is_empty() {
        bail!("At least one project binding is required");
    }
    Ok(projects)
}
