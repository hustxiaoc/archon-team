import { Link } from "react-router-dom";
import type { RunSummary } from "@/lib/api";
import { formatDate, shortId } from "@/lib/format";
import { StatusBadge } from "@/components/status-badge";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";

export function RunTable({ runs }: { runs: RunSummary[] }) {
  if (runs.length === 0) {
    return <div className="rounded-xl border border-dashed p-12 text-center text-sm text-muted-foreground">No workflow runs yet.</div>;
  }
  return (
    <div className="rounded-xl border bg-card">
      <Table>
        <TableHeader><TableRow><TableHead>Run</TableHead><TableHead>Workflow</TableHead><TableHead>Project</TableHead><TableHead>Worker</TableHead><TableHead>Status</TableHead><TableHead>Created</TableHead></TableRow></TableHeader>
        <TableBody>
          {runs.map((run) => (
            <TableRow key={run.id}>
              <TableCell><Link className="font-mono text-xs font-medium text-foreground hover:underline" to={`/runs/${run.id}`}>{shortId(run.id)}</Link></TableCell>
              <TableCell className="font-medium">{run.workflow_name}{run.workflow_version !== null && <span className="ml-2 text-xs font-normal text-muted-foreground">v{run.workflow_version}</span>}</TableCell>
              <TableCell className="text-muted-foreground">{run.project_id}</TableCell>
              <TableCell className="text-muted-foreground">{run.worker_name ?? "Unassigned"}</TableCell>
              <TableCell><StatusBadge status={run.status} /></TableCell>
              <TableCell className="whitespace-nowrap text-muted-foreground">{formatDate(run.created_at)}</TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>
    </div>
  );
}
