import { lazy, Suspense, useMemo, useState } from "react";
import { ArrowLeft, Ban, Download, FileText, ListTree, LoaderCircle, Network, PanelLeftClose, PanelLeftOpen } from "lucide-react";
import { Link, useParams } from "react-router-dom";
import { api, type ArtifactSummary } from "@/lib/api";
import { formatBytes, formatDate, shortId } from "@/lib/format";
import { useApiQuery } from "@/lib/use-api-query";
import { parseWorkflowGraph } from "@/lib/workflow-graph";
import { deriveWorkflowNodeStates } from "@/lib/workflow-run";
import { cn } from "@/lib/utils";
import { ExecutionLogPanel } from "@/components/execution-log-panel";
import { PageHeader } from "@/components/page-header";
import { StatusBadge } from "@/components/status-badge";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";

const WorkflowGraph = lazy(() => import("@/components/workflow-graph"));

type DetailView = "events" | "artifacts";

export function RunDetailPage() {
  const { id = "" } = useParams();
  const run = useApiQuery(`run-${id}`, () => api.getRun(id));
  const workflow = useApiQuery(`run-workflow-${id}`, () => api.getRunWorkflow(id), 0);
  const events = useApiQuery(`events-${id}`, () => api.listEvents(id));
  const artifacts = useApiQuery(`artifacts-${id}`, () => api.listArtifacts(id));
  const [cancelling, setCancelling] = useState(false);
  const [preview, setPreview] = useState<{ path: string; content: string }>();
  const [previewLoading, setPreviewLoading] = useState(false);
  const [detailView, setDetailView] = useState<DetailView>("events");
  const [graphMinimized, setGraphMinimized] = useState(false);
  const [selectedNodeId, setSelectedNodeId] = useState<string>();
  const graphModel = useMemo(
    () => workflow.data?.definition ? parseWorkflowGraph(workflow.data.definition) : { nodes: [], edges: [], issues: [] },
    [workflow.data?.definition],
  );
  const knownNodeIds = useMemo(() => graphModel.nodes.map((node) => node.id), [graphModel.nodes]);
  const nodeStates = useMemo(
    () => deriveWorkflowNodeStates(events.data ?? [], knownNodeIds),
    [events.data, knownNodeIds],
  );
  const selectedNode = graphModel.nodes.find((node) => node.id === selectedNodeId);

  async function cancel() {
    setCancelling(true);
    try {
      await api.cancelRun(id);
      await run.refresh();
    } finally {
      setCancelling(false);
    }
  }

  async function openArtifact(artifact: ArtifactSummary, download = false) {
    setPreviewLoading(true);
    try {
      const blob = await api.downloadArtifact(id, artifact.path);
      if (download) {
        const url = URL.createObjectURL(blob);
        const anchor = document.createElement("a");
        anchor.href = url;
        anchor.download = artifact.path.split("/").pop() ?? "artifact";
        anchor.click();
        URL.revokeObjectURL(url);
      } else {
        setPreview({ path: artifact.path, content: await blob.text() });
      }
    } finally {
      setPreviewLoading(false);
    }
  }

  function selectGraphNode(nodeId: string | undefined) {
    setSelectedNodeId(nodeId);
    if (nodeId) setDetailView("events");
  }

  const data = run.data;
  const isTerminal = data ? ["completed", "failed", "cancelled", "orphaned", "cancelling"].includes(data.status) : true;
  const viewTabs = [
    { value: "events" as const, label: "Events", icon: ListTree },
    { value: "artifacts" as const, label: "Artifacts", icon: FileText },
  ];
  return (
    <>
      <Link to="/runs" className="mb-3 inline-flex items-center gap-2 text-sm text-muted-foreground hover:text-foreground"><ArrowLeft className="size-4" />Back to runs</Link>
      <PageHeader
        title={data?.workflow_name ?? "Workflow run"}
        description={data ? `${data.project_id} · ${shortId(data.id)}${data.workflow_version !== null ? ` · Workflow v${data.workflow_version}` : ""}` : "Loading run details"}
        action={data && <Button variant="outline" disabled={isTerminal || cancelling} onClick={() => void cancel()}><Ban />{cancelling ? "Requesting…" : "Cancel run"}</Button>}
      />
      {run.error && <p className="mb-4 text-sm text-red-600 dark:text-red-400">{run.error}</p>}
      {data && (
        <>
          <Card className="mb-4">
            <CardContent className="flex flex-wrap items-center gap-x-8 gap-y-3 p-4">
              <div><div className="text-[10px] uppercase tracking-wider text-muted-foreground">Status</div><div className="mt-1.5"><StatusBadge status={data.status} /></div></div>
              <div><div className="text-[10px] uppercase tracking-wider text-muted-foreground">Worker</div><div className="mt-1.5 text-sm font-medium">{data.worker_name ?? "Waiting for assignment"}</div></div>
              <div><div className="text-[10px] uppercase tracking-wider text-muted-foreground">Started</div><div className="mt-1.5 text-sm font-medium">{formatDate(data.started_at)}</div></div>
              <div><div className="text-[10px] uppercase tracking-wider text-muted-foreground">Archon run</div><div className="mt-1.5 font-mono text-xs">{data.archon_run_id ? shortId(data.archon_run_id) : "—"}</div></div>
              <div className="min-w-56 flex-1"><div className="text-[10px] uppercase tracking-wider text-muted-foreground">Message</div><p className="mt-1.5 truncate text-sm" title={data.message}>{data.message}</p></div>
              {data.error && <div className="w-full rounded-md border border-red-500/25 bg-red-500/10 p-3 text-sm text-red-600 dark:text-red-400">{data.error}</div>}
            </CardContent>
          </Card>
          <Card>
            <CardHeader className="border-b p-4">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div><CardTitle className="text-sm">Execution workspace</CardTitle><CardDescription className="mt-1 text-xs">Select a graph node to inspect its detailed execution logs.</CardDescription></div>
                <div className="flex rounded-md border p-0.5">
                  {viewTabs.map(({ value, label, icon: Icon }) => <Button key={value} type="button" variant="ghost" size="sm" className={cn("h-7 px-2.5 text-xs", detailView === value && "bg-secondary")} onClick={() => setDetailView(value)}><Icon />{label}{value === "artifacts" && <Badge variant="secondary" className="ml-1">{artifacts.data?.length ?? 0}</Badge>}</Button>)}
                </div>
              </div>
            </CardHeader>
            <CardContent className="p-0">
              <div className="flex min-h-[680px] flex-col lg:h-[calc(100vh-295px)] lg:flex-row">
                <aside className={cn("flex shrink-0 flex-col border-b lg:border-b-0 lg:border-r", graphMinimized ? "lg:w-12" : "min-h-[520px] lg:min-h-0 lg:w-[52%] xl:w-[55%]")}>
                  <div className="flex h-11 shrink-0 items-center gap-2 border-b px-3">
                    {!graphMinimized && <div className="flex min-w-0 flex-1 items-center gap-2"><Network className="size-4 text-muted-foreground" /><span className="truncate text-xs font-medium">Workflow graph</span><span className="text-[10px] text-muted-foreground">{graphModel.nodes.length} nodes</span></div>}
                    <Button variant="ghost" size="icon" className={cn("size-7", graphMinimized && "mx-auto")} onClick={() => setGraphMinimized((value) => !value)} title={graphMinimized ? "Expand workflow graph" : "Minimize workflow graph"}>{graphMinimized ? <PanelLeftOpen /> : <PanelLeftClose />}</Button>
                  </div>
                  {graphMinimized ? <button className="hidden flex-1 items-start justify-center pt-4 text-muted-foreground hover:bg-secondary lg:flex" onClick={() => setGraphMinimized(false)} title="Expand workflow graph"><span className="text-[10px] [writing-mode:vertical-rl]">Workflow graph</span></button> : <div className="h-[470px] min-w-0 shrink-0 p-2 lg:h-auto lg:min-h-0 lg:flex-1">
                    {workflow.loading && <div className="flex h-full min-h-[470px] items-center justify-center gap-2 text-sm text-muted-foreground"><LoaderCircle className="animate-spin" />Loading workflow snapshot</div>}
                    {workflow.error && <p className="py-10 text-center text-sm text-red-600 dark:text-red-400">{workflow.error}</p>}
                    {!workflow.loading && !workflow.error && workflow.data?.definition && <Suspense fallback={<div className="flex h-full min-h-[470px] items-center justify-center gap-2 text-sm text-muted-foreground"><LoaderCircle className="animate-spin" />Loading graph</div>}><WorkflowGraph definition={workflow.data.definition} nodeStates={nodeStates} height="100%" showNodeDetails={false} fitViewKey={graphMinimized} className="h-full" emptyMessage="This workflow has no nodes." onNodeSelect={selectGraphNode} /></Suspense>}
                    {!workflow.loading && !workflow.error && !workflow.data?.definition && <div className="flex h-full min-h-[470px] items-center justify-center rounded-lg border border-dashed p-8 text-center text-sm text-muted-foreground">This run uses a project checkout or has no managed definition snapshot. Events remain available in the right pane.</div>}
                  </div>}
                </aside>
                <div className="min-w-0 flex-1">
                  {detailView === "events" && <ExecutionLogPanel events={events.data ?? []} knownNodeIds={knownNodeIds} selectedNode={selectedNode} onClearNode={() => setSelectedNodeId(undefined)} className="h-[600px] border-0 lg:h-full lg:min-h-0" />}
                  {detailView === "artifacts" && (
                    <div className="h-[600px] overflow-auto p-5 lg:h-full">
                      {artifacts.data?.length === 0 && <div className="flex h-full min-h-[440px] items-center justify-center rounded-lg border border-dashed text-sm text-muted-foreground">No artifacts available.</div>}
                      {artifacts.data && artifacts.data.length > 0 && <div className="grid gap-3 md:grid-cols-2">
                        {artifacts.data.map((artifact) => <div key={artifact.path} className="flex items-center gap-3 rounded-lg border p-3"><FileText className="size-4 shrink-0 text-muted-foreground" /><button className="min-w-0 flex-1 text-left" onClick={() => void openArtifact(artifact)}><div className="truncate text-sm font-medium">{artifact.path}</div><div className="mt-1 text-xs text-muted-foreground">{formatBytes(artifact.size)}</div></button><Button variant="ghost" size="icon" className="size-8" title="Download artifact" onClick={() => void openArtifact(artifact, true)}><Download /></Button></div>)}
                      </div>}
                      {previewLoading && <div className="mt-4 flex items-center gap-2 text-xs text-muted-foreground"><LoaderCircle className="size-3 animate-spin" />Loading artifact</div>}
                      {preview && <div className="mt-5 rounded-lg border"><div className="border-b px-4 py-3 text-sm font-medium">{preview.path}</div><pre className="max-h-[520px] overflow-auto whitespace-pre-wrap p-4 font-mono text-xs leading-5 text-muted-foreground">{preview.content}</pre></div>}
                    </div>
                  )}
                </div>
              </div>
            </CardContent>
          </Card>
        </>
      )}
    </>
  );
}
