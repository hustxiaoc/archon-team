import { Cpu, FolderGit2 } from "lucide-react";
import { api } from "@/lib/api";
import { formatDate, shortId } from "@/lib/format";
import { useApiQuery } from "@/lib/use-api-query";
import { PageHeader } from "@/components/page-header";
import { Badge } from "@/components/ui/badge";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";

export function WorkersPage() {
  const workers = useApiQuery("workers", api.listWorkers, 5000);
  return (
    <>
      <PageHeader title="Workers" description="Execution agents connected directly to the team control plane." />
      {workers.error && <p className="mb-4 text-sm text-red-600 dark:text-red-400">{workers.error}</p>}
      <div className="grid gap-5 lg:grid-cols-2">
        {workers.data?.map((worker) => (
          <Card key={worker.id}>
            <CardHeader>
              <div className="flex items-start justify-between gap-4"><div><CardTitle className="flex items-center gap-2"><Cpu className="size-4 text-primary" />{worker.name}</CardTitle><CardDescription className="mt-1 font-mono text-xs">{shortId(worker.id)} · Archon {worker.archon_version.replace("Archon CLI v", "")}</CardDescription></div><Badge variant={worker.online ? "success" : "secondary"}>{worker.online ? "online" : "offline"}</Badge></div>
            </CardHeader>
            <CardContent className="space-y-5">
              <div className="grid grid-cols-2 gap-4 text-sm"><div><div className="text-muted-foreground">Available slots</div><div className="mt-1 font-medium">{worker.available_slots} / {worker.max_concurrency}</div></div><div><div className="text-muted-foreground">Last heartbeat</div><div className="mt-1 font-medium">{formatDate(worker.last_heartbeat_at)}</div></div></div>
              <div><div className="mb-2 text-xs font-medium uppercase tracking-wider text-muted-foreground">Project bindings</div><div className="space-y-2">{Object.entries(worker.projects).map(([id, project]) => <div key={id} className="rounded-md border bg-background/50 p-3"><div className="flex items-center gap-2 text-sm font-medium"><FolderGit2 className="size-3.5 text-muted-foreground" />{id}</div><div className="mt-1 truncate font-mono text-xs text-muted-foreground" title={project.path}>{project.path}</div></div>)}</div></div>
              <div className="flex flex-wrap gap-1.5">{[...worker.capabilities.commands, ...worker.capabilities.providers].map((capability) => <Badge key={capability} variant="secondary">{capability}</Badge>)}</div>
            </CardContent>
          </Card>
        ))}
      </div>
      {workers.data?.length === 0 && <div className="rounded-xl border border-dashed p-12 text-center text-sm text-muted-foreground">No workers have registered yet.</div>}
    </>
  );
}
