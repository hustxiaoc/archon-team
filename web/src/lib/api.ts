export type RunStatus =
  | "queued"
  | "claimed"
  | "running"
  | "cancelling"
  | "orphaned"
  | "completed"
  | "failed"
  | "cancelled";

export interface RunSummary {
  id: string;
  project_id: string;
  workflow_name: string;
  workflow_id: string | null;
  workflow_version: number | null;
  message: string;
  inputs: Record<string, unknown>;
  status: RunStatus;
  worker_id: string | null;
  worker_name: string | null;
  archon_run_id: string | null;
  error: string | null;
  created_at: string;
  started_at: string | null;
  completed_at: string | null;
}

export interface RunWorkflowDefinition {
  workflow_name: string;
  workflow_version: number | null;
  definition: string | null;
}

export interface WorkerSummary {
  id: string;
  name: string;
  online: boolean;
  archon_version: string;
  capabilities: { providers: string[]; commands: string[] };
  projects: Record<string, { path: string }>;
  max_concurrency: number;
  available_slots: number;
  last_heartbeat_at: string;
}

export interface RunEvent {
  sequence: number;
  event_type: string;
  payload: unknown;
  observed_at: string;
}

export interface ArtifactSummary {
  path: string;
  size: number;
  sha256: string;
  created_at: string;
}

export interface WorkflowSummary {
  id: string;
  project_id: string;
  name: string;
  description: string;
  version: number;
  created_at: string;
  updated_at: string;
}

export interface WorkflowDetail extends WorkflowSummary {
  definition: string;
}

export interface WorkflowInput {
  project_id: string;
  name: string;
  description: string;
  definition: string;
}

export interface CreateRunRequest {
  project_id: string;
  workflow_name: string;
  message: string;
  inputs: Record<string, unknown>;
  workflow_id?: string;
}

const API_URL = (import.meta.env.VITE_API_URL as string | undefined)?.replace(/\/$/, "") ?? "";
const TOKEN_KEY = "archon-team.api-token";

export const auth = {
  get: () => localStorage.getItem(TOKEN_KEY),
  set: (token: string) => localStorage.setItem(TOKEN_KEY, token),
  clear: () => localStorage.removeItem(TOKEN_KEY),
};

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const headers = new Headers(init?.headers);
  const token = auth.get();
  if (token) headers.set("Authorization", `Bearer ${token}`);
  if (init?.body) headers.set("Content-Type", "application/json");
  const response = await fetch(`${API_URL}${path}`, { ...init, headers });
  if (response.status === 401) {
    auth.clear();
    window.dispatchEvent(new Event("archon-team:unauthorized"));
  }
  if (!response.ok) {
    const body = (await response.json().catch(() => null)) as { error?: string } | null;
    throw new Error(body?.error ?? `Request failed with status ${response.status}`);
  }
  if (response.status === 204) return undefined as T;
  return (await response.json()) as T;
}

export const api = {
  listWorkflows: (projectId?: string) => request<WorkflowSummary[]>(`/api/v1/workflows${projectId ? `?project_id=${encodeURIComponent(projectId)}` : ""}`),
  getWorkflow: (id: string) => request<WorkflowDetail>(`/api/v1/workflows/${id}`),
  createWorkflow: (input: WorkflowInput) =>
    request<WorkflowDetail>("/api/v1/workflows", { method: "POST", body: JSON.stringify(input) }),
  updateWorkflow: (id: string, input: WorkflowInput & { version: number }) =>
    request<WorkflowDetail>(`/api/v1/workflows/${id}`, { method: "PUT", body: JSON.stringify(input) }),
  deleteWorkflow: (id: string) => request<void>(`/api/v1/workflows/${id}`, { method: "DELETE" }),
  listRuns: () => request<RunSummary[]>("/api/v1/runs"),
  getRun: (id: string) => request<RunSummary>(`/api/v1/runs/${id}`),
  getRunWorkflow: (id: string) => request<RunWorkflowDefinition>(`/api/v1/runs/${id}/workflow`),
  createRun: (input: CreateRunRequest) =>
    request<RunSummary>("/api/v1/runs", { method: "POST", body: JSON.stringify(input) }),
  cancelRun: (id: string) => request<RunSummary>(`/api/v1/runs/${id}/cancel`, { method: "POST" }),
  listWorkers: () => request<WorkerSummary[]>("/api/v1/workers"),
  listEvents: (id: string) => request<RunEvent[]>(`/api/v1/runs/${id}/events`),
  listArtifacts: (id: string) => request<ArtifactSummary[]>(`/api/v1/runs/${id}/artifacts`),
  downloadArtifact: async (id: string, path: string) => {
    const response = await fetch(
      `${API_URL}/api/v1/runs/${id}/artifacts/${path.split("/").map(encodeURIComponent).join("/")}`,
      { headers: { Authorization: `Bearer ${auth.get() ?? ""}` } },
    );
    if (!response.ok) throw new Error("Failed to download artifact");
    return response.blob();
  },
};
