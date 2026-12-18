use anyhow::{Context, Result, bail};
use archon_team_contracts::*;
use reqwest::{Response, StatusCode};
use serde::{Serialize, de::DeserializeOwned};
use uuid::Uuid;

#[derive(Clone)]
pub struct TeamClient {
    http: reqwest::Client,
    base_url: String,
    token: String,
}

impl TeamClient {
    pub fn new(base_url: String, token: String) -> Self {
        Self {
            http: reqwest::Client::new(),
            base_url,
            token,
        }
    }

    pub async fn register(
        base_url: &str,
        enrollment_token: &str,
        request: &RegisterWorkerRequest,
    ) -> Result<RegisterWorkerResponse> {
        let response = reqwest::Client::new()
            .post(format!("{base_url}/api/worker/v1/register"))
            .bearer_auth(enrollment_token)
            .json(request)
            .send()
            .await?;
        decode(response).await
    }

    pub async fn heartbeat(&self, request: &HeartbeatRequest) -> Result<()> {
        let response = self.post("/api/worker/v1/heartbeat", request).await?;
        empty(response).await
    }

    pub async fn claim(&self, wait_seconds: u64) -> Result<Option<ExecutionJob>> {
        let response = self
            .post(
                "/api/worker/v1/executions/claim",
                &ClaimRequest { wait_seconds },
            )
            .await?;
        let response: ClaimResponse = decode(response).await?;
        Ok(response.execution)
    }

    pub async fn started(&self, execution_id: Uuid, request: &StartedRequest) -> Result<()> {
        let response = self
            .post(
                &format!("/api/worker/v1/executions/{execution_id}/started"),
                request,
            )
            .await?;
        empty(response).await
    }

    pub async fn renew_lease(&self, execution_id: Uuid, proof: &ExecutionProof) -> Result<()> {
        let response = self
            .post(
                &format!("/api/worker/v1/executions/{execution_id}/lease"),
                proof,
            )
            .await?;
        empty(response).await
    }

    pub async fn send_events(
        &self,
        execution_id: Uuid,
        request: &EventBatchRequest,
    ) -> Result<i64> {
        let response = self
            .post(
                &format!("/api/worker/v1/executions/{execution_id}/events:batch"),
                request,
            )
            .await?;
        let response: EventBatchResponse = decode(response).await?;
        Ok(response.acknowledged_sequence)
    }

    pub async fn complete(&self, execution_id: Uuid, request: &CompleteRequest) -> Result<()> {
        let response = self
            .post(
                &format!("/api/worker/v1/executions/{execution_id}/complete"),
                request,
            )
            .await?;
        empty(response).await
    }

    pub async fn upload_artifact(
        &self,
        execution_id: Uuid,
        proof: &ExecutionProof,
        path: &str,
        content: Vec<u8>,
    ) -> Result<()> {
        let encoded_path = path
            .split('/')
            .map(urlencoding::encode)
            .collect::<Vec<_>>()
            .join("/");
        let response = self
            .http
            .put(format!(
                "{}/api/worker/v1/executions/{execution_id}/artifacts/{encoded_path}?attempt={}&fencing_token={}",
                self.base_url, proof.attempt, proof.fencing_token
            ))
            .bearer_auth(&self.token)
            .header(reqwest::header::CONTENT_TYPE, "application/octet-stream")
            .body(content)
            .send()
            .await?;
        empty(response).await
    }

    pub async fn commands(
        &self,
        execution_id: Uuid,
        proof: &ExecutionProof,
    ) -> Result<Vec<WorkerCommand>> {
        let response = self
            .http
            .get(format!(
                "{}/api/worker/v1/executions/{execution_id}/commands?attempt={}&fencing_token={}",
                self.base_url, proof.attempt, proof.fencing_token
            ))
            .bearer_auth(&self.token)
            .send()
            .await?;
        decode(response).await
    }

    pub async fn acknowledge_command(
        &self,
        execution_id: Uuid,
        command_id: Uuid,
        proof: &ExecutionProof,
        request: &CommandAckRequest,
    ) -> Result<()> {
        let response = self
            .http
            .post(format!(
                "{}/api/worker/v1/executions/{execution_id}/commands/{command_id}/ack?attempt={}&fencing_token={}",
                self.base_url, proof.attempt, proof.fencing_token
            ))
            .bearer_auth(&self.token)
            .json(request)
            .send()
            .await?;
        empty(response).await
    }

    async fn post<T: Serialize + ?Sized>(&self, path: &str, body: &T) -> Result<Response> {
        self.http
            .post(format!("{}{path}", self.base_url))
            .bearer_auth(&self.token)
            .json(body)
            .send()
            .await
            .context("failed to reach Archon Team server")
    }
}

async fn empty(response: Response) -> Result<()> {
    if response.status().is_success() {
        return Ok(());
    }
    response_error(response).await
}

async fn decode<T: DeserializeOwned>(response: Response) -> Result<T> {
    if !response.status().is_success() {
        return response_error(response).await;
    }
    response.json().await.context("invalid server response")
}

async fn response_error<T>(response: Response) -> Result<T> {
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    let detail: String = body.chars().take(1000).collect();
    if status == StatusCode::UNAUTHORIZED {
        bail!("worker authentication failed");
    }
    bail!("server returned {status}: {detail}")
}
