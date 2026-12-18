import { useEffect, useState, type FormEvent } from "react";
import { Play } from "lucide-react";
import { Link, useNavigate, useSearchParams } from "react-router-dom";
import { api } from "@/lib/api";
import { useApiQuery } from "@/lib/use-api-query";
import { PageHeader } from "@/components/page-header";
import { RunTable } from "@/components/run-table";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";

export function RunsPage() {
  const runs = useApiQuery("runs", api.listRuns);
  const workers = useApiQuery("run-workers", api.listWorkers, 5000);
  const workflows = useApiQuery("run-workflows", api.listWorkflows, 5000);
  const [searchParams] = useSearchParams();
  const [projectId, setProjectId] = useState("");
  const [selectedWorkflowId, setSelectedWorkflowId] = useState(() => searchParams.get("workflow_id") ?? "");
  const [workflow, setWorkflow] = useState("worker-smoke");
  const [message, setMessage] = useState("Verify distributed worker execution from Archon Team");
  const [inputs, setInputs] = useState("{}");
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string>();
  const navigate = useNavigate();
  const projects = [...new Set(workers.data?.flatMap((worker) => Object.keys(worker.projects)) ?? [])];

  useEffect(() => {
    if (!selectedWorkflowId) return;
    const selected = workflows.data?.find((item) => item.id === selectedWorkflowId);
    if (selected) {
      setProjectId(selected.project_id);
      setWorkflow(selected.name);
    }
  }, [selectedWorkflowId, workflows.data]);

  useEffect(() => {
    if (!selectedWorkflowId && !projectId && projects.length > 0) setProjectId(projects[0]);
  }, [projectId, projects, selectedWorkflowId]);

  async function submit(event: FormEvent) {
    event.preventDefault();
    setSubmitting(true);
    setError(undefined);
    try {
      const parsedInputs = JSON.parse(inputs) as unknown;
      if (!parsedInputs || Array.isArray(parsedInputs) || typeof parsedInputs !== "object") throw new Error("Inputs must be a JSON object");
      const run = await api.createRun({
        project_id: projectId,
        workflow_name: workflow,
        workflow_id: selectedWorkflowId || undefined,
        message,
        inputs: parsedInputs as Record<string, unknown>,
      });
      navigate(`/runs/${run.id}`);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Failed to create run");
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <>
      <PageHeader title="Workflow runs" description="Queue work for a project-bound worker and inspect its execution." />
      <Card className="mb-8">
        <CardHeader><CardTitle>Start a new run</CardTitle><CardDescription>Use a managed definition or enter a workflow available in the project checkout.</CardDescription></CardHeader>
        <CardContent>
          <form onSubmit={submit} className="grid gap-5">
            <div className="grid gap-4 md:grid-cols-2">
              <div className="space-y-2"><Label htmlFor="project">Project</Label><Input id="project" list="worker-projects" value={projectId} onChange={(event) => setProjectId(event.target.value)} placeholder="project-id" readOnly={Boolean(selectedWorkflowId)} required /><datalist id="worker-projects">{projects.map((project) => <option key={project} value={project} />)}</datalist></div>
              <div className="space-y-2">
                <Label htmlFor="managed-workflow">Workflow source</Label>
                <select id="managed-workflow" className="h-9 w-full rounded-md border border-input bg-transparent px-3 py-1 text-sm shadow-sm" value={selectedWorkflowId} onChange={(event) => setSelectedWorkflowId(event.target.value)}>
                  <option value="">Project checkout</option>
                  {workflows.data?.map((item) => <option key={item.id} value={item.id}>{item.project_id} / {item.name} (v{item.version})</option>)}
                </select>
                <p className="text-xs text-muted-foreground"><Link to="/workflows" className="hover:text-foreground hover:underline">Manage workflow definitions</Link></p>
              </div>
            </div>
            {!selectedWorkflowId && <div className="space-y-2"><Label htmlFor="workflow">Workflow name</Label><Input id="workflow" value={workflow} onChange={(event) => setWorkflow(event.target.value)} required /></div>}
            <div className="space-y-2"><Label htmlFor="message">Run message</Label><Textarea id="message" value={message} onChange={(event) => setMessage(event.target.value)} required /></div>
            <div className="space-y-2"><Label htmlFor="inputs">Inputs as JSON</Label><Textarea id="inputs" className="min-h-20 font-mono text-xs" value={inputs} onChange={(event) => setInputs(event.target.value)} /></div>
            {error && <p className="text-sm text-red-600 dark:text-red-400">{error}</p>}
            <div><Button type="submit" disabled={submitting}><Play />{submitting ? "Queueing…" : "Start run"}</Button></div>
          </form>
        </CardContent>
      </Card>
      {runs.error && <p className="mb-4 text-sm text-red-600 dark:text-red-400">{runs.error}</p>}
      <RunTable runs={runs.data ?? []} />
    </>
  );
}
