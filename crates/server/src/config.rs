use anyhow::{Context, Result};
use std::{env, net::SocketAddr, path::PathBuf};

#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub bind_addr: SocketAddr,
    pub api_token: String,
    pub enrollment_token: String,
    pub artifact_dir: PathBuf,
    pub web_dist: PathBuf,
}

impl Config {
    pub fn from_env() -> Result<Self> {
        let database_url = env::var("DATABASE_URL").context("DATABASE_URL is required")?;
        let bind_addr = env::var("BIND_ADDR")
            .unwrap_or_else(|_| "0.0.0.0:3200".to_string())
            .parse()
            .context("BIND_ADDR must be a socket address")?;
        let api_token = required_token("ARCHON_TEAM_API_TOKEN", 1)?;
        let enrollment_token = required_token("ARCHON_TEAM_ENROLLMENT_TOKEN", 16)?;
        let artifact_dir = env::var_os("ARTIFACT_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("./data/artifacts"));
        let web_dist = env::var_os("WEB_DIST")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("./web/dist"));
        Ok(Self {
            database_url,
            bind_addr,
            api_token,
            enrollment_token,
            artifact_dir,
            web_dist,
        })
    }
}

fn required_token(name: &str, minimum_length: usize) -> Result<String> {
    let value = env::var(name).with_context(|| format!("{name} is required"))?;
    if value.len() < minimum_length {
        anyhow::bail!("{name} must contain at least {minimum_length} characters");
    }
    Ok(value)
}
