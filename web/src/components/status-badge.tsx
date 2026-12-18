import type { RunStatus } from "@/lib/api";
import { Badge } from "@/components/ui/badge";
import { Circle, CircleCheck, CircleX, LoaderCircle, PauseCircle } from "lucide-react";

export function StatusBadge({ status }: { status: RunStatus }) {
  const config = {
    queued: { variant: "secondary", icon: Circle },
    claimed: { variant: "secondary", icon: Circle },
    running: { variant: "default", icon: LoaderCircle },
    cancelling: { variant: "warning", icon: LoaderCircle },
    orphaned: { variant: "warning", icon: PauseCircle },
    completed: { variant: "success", icon: CircleCheck },
    failed: { variant: "destructive", icon: CircleX },
    cancelled: { variant: "secondary", icon: CircleX },
  } as const;
  const { variant, icon: Icon } = config[status];
  return (
    <Badge variant={variant} className="gap-1.5">
      <Icon className={`size-3 ${["running", "cancelling"].includes(status) ? "animate-spin" : ""}`} />
      {status}
    </Badge>
  );
}
