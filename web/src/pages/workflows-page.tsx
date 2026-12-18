import { lazy, Suspense, useEffect, useMemo, useState, type FormEvent } from "react";
import { ArrowLeft, Code2, Columns2, FileCode2, LoaderCircle, Network, Pencil, Play, Plus, Save, Search, Trash2 } from "lucide-react";
import { useNavigate } from "react-router-dom";
import { api, type WorkflowDetail, type WorkflowInput } from "@/lib/api";
import { formatDate } from "@/lib/format";
import { useApiQuery } from "@/lib/use-api-query";
import { PageHeader } from "@/components/page-header";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { Textarea } from "@/components/ui/textarea";
import { cn } from "@/lib/utils";

const WorkflowGraph = lazy(() => import("@/components/workflow-graph"));

type WorkflowDraft = WorkflowInput & { version: number };
type DefinitionView = "graph" | "yaml" | "split";

const definitionTemplate = `name: new-workflow
description: Describe what this workflow accomplishes
nodes:
  - id: execute
    prompt: |
      Complete the requested task.
      $message
`;

function draftFromWorkflow(workflow: WorkflowDetail): WorkflowDraft {
  return {
    project_id: workflow.project_id,
    name: workflow.name,
    description: workflow.description,
    definition: workflow.definition,
    version: workflow.version,
  };
}

export function WorkflowsPage() {
  const workflows = useApiQuery("workflows", api.listWorkflows, 5000);
  const workers = useApiQuery("workflow-workers", api.listWorkers, 5000);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [draft, setDraft] = useState<WorkflowDraft | null>(null);
  const [editorOpen, setEditorOpen] = useState(false);
  const [definitionView, setDefinitionView] = useState<DefinitionView>("graph");
  const [search, setSearch] = useState("");
  const [projectFilter, setProjectFilter] = useState("");
  const [loadingDetail, setLoadingDetail] = useState(false);
  const [saving, setSaving] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [error, setError] = useState<string>();
  const [notice, setNotice] = useState<string>();
  const navigate = useNavigate();
  const projects = [...new Set(workers.data?.flatMap((worker) => Object.keys(worker.projects)) ?? [])];
  const workflowProjects = useMemo(() => [...new Set(workflows.data?.map((workflow) => workflow.project_id) ?? [])].sort(), [workflows.data]);
  const filteredWorkflows = useMemo(() => {
    const query = search.trim().toLowerCase();
    return (workflows.data ?? []).filter((workflow) => {
      if (projectFilter && workflow.project_id !== projectFilter) return false;
      return !query || `${workflow.name} ${workflow.description} ${workflow.project_id}`.toLowerCase().includes(query);
    });
  }, [workflows.data, projectFilter, search]);

  useEffect(() => {
    if (draft?.project_id || projects.length === 0) return;
    setDraft((current) => current ? { ...current, project_id: projects[0] } : current);
  }, [draft?.project_id, projects]);

  function newWorkflow() {
    setSelectedId(null);
    setDraft({ project_id: draft?.project_id ?? projects[0] ?? "", name: "new-workflow", description: "", definition: definitionTemplate, version: 0 });
    setEditorOpen(true);
    setError(undefined);
    setNotice(undefined);
  }

  function closeEditor() {
    setEditorOpen(false);
    setSelectedId(null);
    setDraft(null);
    setError(undefined);
    setNotice(undefined);
  }

  async function openWorkflow(id: string) {
    setEditorOpen(true);
    setSelectedId(id);
    setDraft(null);
    setLoadingDetail(true);
    setError(undefined);
    setNotice(undefined);
    try {
      const workflow = await api.getWorkflow(id);
      setDraft(draftFromWorkflow(workflow));
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Failed to load workflow");
    } finally {
      setLoadingDetail(false);
    }
  }

  function updateName(name: string) {
    setDraft((current) => current ? {
      ...current,
      name,
      definition: current.definition.replace(/^name:.*$/m, `name: ${name || "new-workflow"}`),
    } : current);
  }

  async function save(event: FormEvent) {
    event.preventDefault();
    if (!draft) return;
    setSaving(true);
    setError(undefined);
    setNotice(undefined);
    try {
      const input = { project_id: draft.project_id, name: draft.name, description: draft.description, definition: draft.definition };
      const workflow = selectedId
        ? await api.updateWorkflow(selectedId, { ...input, version: draft.version })
        : await api.createWorkflow(input);
      setSelectedId(workflow.id);
      setDraft(draftFromWorkflow(workflow));
      setNotice(`Saved workflow version ${workflow.version}.`);
      await workflows.refresh();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Failed to save workflow");
    } finally {
      setSaving(false);
    }
  }

  async function remove() {
    if (!selectedId || !draft || !window.confirm(`Delete workflow "${draft.name}"? Existing runs will keep their definition snapshots.`)) return;
    setDeleting(true);
    setError(undefined);
    setNotice(undefined);
    try {
      await api.deleteWorkflow(selectedId);
      setSelectedId(null);
      setDraft(null);
      setEditorOpen(false);
      setNotice("Workflow deleted.");
      await workflows.refresh();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "Failed to delete workflow");
    } finally {
      setDeleting(false);
    }
  }

  const views = [
    { value: "graph" as const, label: "Graph", icon: Network },
    { value: "yaml" as const, label: "YAML", icon: Code2 },
    { value: "split" as const, label: "Split", icon: Columns2 },
  ];
  return (
    <>
      <PageHeader
        title="Workflows"
        description="Create and maintain versioned Archon YAML definitions for each project."
        action={!editorOpen && <Button onClick={newWorkflow}><Plus />New workflow</Button>}
      />
      {workflows.error && <p className="mb-4 text-sm text-red-600 dark:text-red-400">{workflows.error}</p>}
      {error && <p className="mb-4 rounded-md border border-red-500/25 bg-red-500/10 p-3 text-sm text-red-600 dark:text-red-400">{error}</p>}
      {notice && <p className="mb-4 text-sm text-green-700 dark:text-green-400">{notice}</p>}
      {!editorOpen ? (
        <Card>
          <CardHeader className="border-b p-4">
            <div className="flex flex-wrap items-center justify-between gap-4">
              <div><CardTitle className="text-sm">Workflow library</CardTitle><CardDescription className="mt-1 text-xs">{workflows.data?.length ?? 0} managed definitions</CardDescription></div>
              <div className="flex flex-wrap items-center gap-2">
                <div className="relative"><Search className="pointer-events-none absolute left-3 top-2.5 size-4 text-muted-foreground" /><Input className="w-64 pl-9" value={search} onChange={(event) => setSearch(event.target.value)} placeholder="Search workflows" aria-label="Search workflows" /></div>
                <select className="h-9 rounded-md border border-input bg-transparent px-3 text-sm" value={projectFilter} onChange={(event) => setProjectFilter(event.target.value)} aria-label="Filter workflows by project"><option value="">All projects</option>{workflowProjects.map((project) => <option key={project} value={project}>{project}</option>)}</select>
              </div>
            </div>
          </CardHeader>
          <CardContent className="p-0">
            {workflows.loading && <div className="flex h-64 items-center justify-center gap-2 text-sm text-muted-foreground"><LoaderCircle className="animate-spin" />Loading workflows</div>}
            {!workflows.loading && filteredWorkflows.length > 0 && <Table>
              <TableHeader><TableRow><TableHead>Workflow</TableHead><TableHead>Project</TableHead><TableHead>Description</TableHead><TableHead>Version</TableHead><TableHead>Updated</TableHead><TableHead className="text-right">Actions</TableHead></TableRow></TableHeader>
              <TableBody>{filteredWorkflows.map((workflow) => <TableRow key={workflow.id} className="cursor-pointer" onClick={() => void openWorkflow(workflow.id)}>
                <TableCell><div className="flex items-center gap-2"><div className="flex size-8 items-center justify-center rounded-md bg-secondary"><FileCode2 className="size-4 text-muted-foreground" /></div><span className="font-medium">{workflow.name}</span></div></TableCell>
                <TableCell><Badge variant="outline">{workflow.project_id}</Badge></TableCell>
                <TableCell className="max-w-md"><span className="block truncate text-muted-foreground" title={workflow.description}>{workflow.description || "No description"}</span></TableCell>
                <TableCell><Badge variant="secondary">v{workflow.version}</Badge></TableCell>
                <TableCell className="whitespace-nowrap text-muted-foreground">{formatDate(workflow.updated_at)}</TableCell>
                <TableCell><div className="flex justify-end gap-1"><Button variant="ghost" size="sm" onClick={(event) => { event.stopPropagation(); navigate(`/runs?workflow_id=${workflow.id}`); }}><Play />Run</Button><Button variant="ghost" size="sm" onClick={(event) => { event.stopPropagation(); void openWorkflow(workflow.id); }}><Pencil />Edit</Button></div></TableCell>
              </TableRow>)}</TableBody>
            </Table>}
            {!workflows.loading && filteredWorkflows.length === 0 && <div className="flex h-64 flex-col items-center justify-center text-center"><FileCode2 className="mb-3 size-8 text-muted-foreground" /><p className="text-sm font-medium">{workflows.data?.length ? "No workflows match the current filters" : "No managed workflows yet"}</p><p className="mt-1 text-sm text-muted-foreground">{workflows.data?.length ? "Clear the search or project filter to see more workflows." : "Create a workflow to start building your library."}</p></div>}
          </CardContent>
        </Card>
      ) : (
        <div>
          <Button variant="ghost" size="sm" className="mb-3 px-0 text-muted-foreground" onClick={closeEditor}><ArrowLeft />Back to workflow list</Button>
          <Card>
            <CardHeader className="border-b p-4">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div><CardTitle className="text-sm">{draft?.name ?? "Workflow editor"}</CardTitle><CardDescription className="mt-1 text-xs">{draft ? `${draft.project_id} · Version ${draft.version || "draft"}` : "Loading the selected workflow."}</CardDescription></div>
                {selectedId && draft && <Button variant="outline" size="sm" onClick={() => navigate(`/runs?workflow_id=${selectedId}`)}><Play />Start run</Button>}
              </div>
            </CardHeader>
            <CardContent className="p-0">
              {loadingDetail && <div className="flex h-[680px] items-center justify-center gap-2 text-sm text-muted-foreground"><LoaderCircle className="animate-spin" />Loading workflow</div>}
              {!loadingDetail && !draft && <div className="flex h-[680px] flex-col items-center justify-center px-6 text-center"><FileCode2 className="mb-4 size-8 text-muted-foreground" /><p className="text-sm font-medium">The workflow could not be loaded</p><Button variant="outline" size="sm" className="mt-4" onClick={closeEditor}>Return to workflow list</Button></div>}
              {!loadingDetail && draft && (
                <form onSubmit={save}>
                  <div className="grid gap-3 p-4 md:grid-cols-[1fr_1fr_1.4fr]">
                    <div className="space-y-1.5"><Label htmlFor="workflow-project" className="text-xs">Project</Label><Input id="workflow-project" list="workflow-projects" value={draft.project_id} onChange={(event) => setDraft({ ...draft, project_id: event.target.value })} placeholder="project-id" required /><datalist id="workflow-projects">{projects.map((project) => <option key={project} value={project} />)}</datalist></div>
                    <div className="space-y-1.5"><Label htmlFor="workflow-name" className="text-xs">Name</Label><Input id="workflow-name" value={draft.name} onChange={(event) => updateName(event.target.value)} pattern="[A-Za-z0-9](?:[A-Za-z0-9._-]{0,98}[A-Za-z0-9])?" title="Use letters, numbers, dots, hyphens, or underscores, starting and ending with a letter or number" required /></div>
                    <div className="space-y-1.5"><Label htmlFor="workflow-description" className="text-xs">Description</Label><Input id="workflow-description" value={draft.description} onChange={(event) => setDraft({ ...draft, description: event.target.value })} placeholder="What this workflow does" maxLength={2000} /></div>
                  </div>
                  <div className="flex flex-wrap items-center justify-between gap-3 border-y px-4 py-2.5">
                    <div className="flex items-center gap-3"><span className="text-xs font-medium">Definition</span>{selectedId && <span className="text-[10px] text-muted-foreground">Updated {formatDate(workflows.data?.find((workflow) => workflow.id === selectedId)?.updated_at ?? null)}</span>}</div>
                    <div className="flex rounded-md border p-0.5">{views.map(({ value, label, icon: Icon }) => <Button key={value} type="button" variant="ghost" size="sm" className={cn("h-7 px-2.5 text-xs", definitionView === value && "bg-secondary")} onClick={() => setDefinitionView(value)}><Icon />{label}</Button>)}</div>
                  </div>
                  <div className={cn("h-[calc(100vh-390px)] min-h-[600px]", definitionView === "split" && "flex")}>
                    {definitionView !== "yaml" && <div className={cn("h-full min-w-0", definitionView === "split" ? "w-1/2" : "w-full")}><Suspense fallback={<div className="flex h-full items-center justify-center gap-2 text-sm text-muted-foreground"><LoaderCircle className="animate-spin" />Loading graph</div>}><WorkflowGraph key={`${selectedId ?? "new"}-${definitionView}`} definition={draft.definition} height="100%" className="h-full rounded-none border-0" /></Suspense></div>}
                    {definitionView !== "graph" && <Textarea id="workflow-definition" className={cn("h-full min-h-0 resize-none rounded-none border-0 font-mono text-xs leading-5", definitionView === "split" && "w-1/2 border-l")} value={draft.definition} onChange={(event) => setDraft({ ...draft, definition: event.target.value })} spellCheck={false} required />}
                  </div>
                  <div className="flex items-center justify-between gap-3 border-t p-3">
                    <Button type="submit" size="sm" disabled={saving || deleting}><Save />{saving ? "Saving…" : "Save workflow"}</Button>
                    {selectedId && <Button type="button" size="sm" variant="destructive" disabled={saving || deleting} onClick={() => void remove()}><Trash2 />{deleting ? "Deleting…" : "Delete"}</Button>}
                  </div>
                </form>
              )}
            </CardContent>
          </Card>
        </div>
      )}
    </>
  );
}
