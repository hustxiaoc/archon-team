import { Activity, CircleCheck, Server, Workflow } from "lucide-react";
import { api } from "@/lib/api";
import { useApiQuery } from "@/lib/use-api-query";
import { PageHeader } from "@/components/page-header";
import { RunTable } from "@/components/run-table";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";

export function OverviewPage() {
  const runs = useApiQuery("overview-runs", api.listRuns);
  const workers = useApiQuery("overview-workers", api.listWorkers, 5000);
  const active = runs.data?.filter((run) => ["queued", "claimed", "running", "cancelling"].includes(run.status)).length ?? 0;
  const online = workers.data?.filter((worker) => worker.online).length ?? 0;
  const completed = runs.data?.filter((run) => run.status === "completed").length ?? 0;
  const metrics = [
    { label: "Active runs", value: active, icon: Activity },
    { label: "Online workers", value: online, icon: Server },
    { label: "Completed runs", value: completed, icon: CircleCheck },
    { label: "Total runs", value: runs.data?.length ?? 0, icon: Workflow },
  ];
  return (
    <>
      <PageHeader title="Team operations" description="Monitor distributed Archon execution from one control plane." />
      <div className="mb-8 grid gap-4 sm:grid-cols-2 xl:grid-cols-4">
        {metrics.map(({ label, value, icon: Icon }) => (
          <Card key={label}><CardHeader className="flex-row items-center justify-between pb-2"><CardTitle className="text-sm font-medium text-muted-foreground">{label}</CardTitle><Icon className="size-4 text-muted-foreground" /></CardHeader><CardContent><div className="text-3xl font-semibold">{value}</div></CardContent></Card>
        ))}
      </div>
      <div className="mb-4 flex items-center justify-between"><h2 className="font-semibold">Recent runs</h2><span className="text-xs text-muted-foreground">Updates automatically</span></div>
      <RunTable runs={runs.data?.slice(0, 8) ?? []} />
    </>
  );
}
