import { useEffect, useMemo, useRef, useState } from "react";
import { ArrowDownToLine, ScrollText, X } from "lucide-react";
import type { RunEvent } from "@/lib/api";
import { workflowEventNodeId } from "@/lib/workflow-run";
import type { WorkflowGraphNode } from "@/lib/workflow-graph";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function textValue(value: unknown): string | undefined {
  if (typeof value === "string") return value;
  if (typeof value === "number" || typeof value === "boolean") return String(value);
  if (value !== undefined && value !== null) return JSON.stringify(value, null, 2);
  return undefined;
}

function eventDetails(event: RunEvent) {
  const payload = isRecord(event.payload) ? event.payload : {};
  const data = isRecord(payload.data) ? payload.data : {};
  const execution = isRecord(payload.execution) ? payload.execution : {};
  const timing = isRecord(execution.timing) ? execution.timing : {};
  const duration = payload.duration_ms ?? data.duration_ms ?? timing.durationMs;
  const output = payload.node_output ?? data.node_output ?? execution.node_output ?? payload.output ?? data.output;
  const error = payload.error ?? data.error ?? execution.error;
  const message = payload.message ?? data.message;
  const content = typeof payload.content === "string" && !/^<[^>]+>$/.test(payload.content) ? payload.content : undefined;
  return {
    duration: typeof duration === "number" ? `${duration} ms` : undefined,
    output: textValue(output) ?? content,
    error: textValue(error),
    message: textValue(message),
  };
}

function logTime(value: string) {
  return new Intl.DateTimeFormat(undefined, { hour: "2-digit", minute: "2-digit", second: "2-digit", hour12: false }).format(new Date(value));
}

export function ExecutionLogPanel({
  events,
  knownNodeIds,
  selectedNode,
  onClearNode,
  onClose,
  className,
}: {
  events: RunEvent[];
  knownNodeIds: string[];
  selectedNode?: WorkflowGraphNode;
  onClearNode?: () => void;
  onClose?: () => void;
  className?: string;
}) {
  const [followLatest, setFollowLatest] = useState(true);
  const scrollRef = useRef<HTMLDivElement>(null);
  const visibleEvents = useMemo(
    () => selectedNode ? events.filter((event) => workflowEventNodeId(event, knownNodeIds) === selectedNode.id) : events,
    [events, knownNodeIds, selectedNode],
  );

  useEffect(() => {
    if (!followLatest || !scrollRef.current) return;
    scrollRef.current.scrollTop = scrollRef.current.scrollHeight;
  }, [visibleEvents.length, selectedNode?.id, followLatest]);

  return (
    <section className={cn("flex min-h-0 flex-col bg-card", className)} aria-label="Execution logs">
      <div className="flex items-center gap-2 border-b px-4 py-3">
        <ScrollText className="size-4 text-muted-foreground" />
        <div className="min-w-0 flex-1"><h3 className="text-sm font-medium">Execution logs</h3><p className="text-[10px] text-muted-foreground">{visibleEvents.length} of {events.length} events</p></div>
        <Button variant={followLatest ? "secondary" : "ghost"} size="sm" className="h-7 px-2 text-[10px]" onClick={() => setFollowLatest((value) => !value)} title="Scroll to the latest event as new events arrive"><ArrowDownToLine />Follow</Button>
        {onClose && <Button variant="ghost" size="icon" className="size-7" onClick={onClose} title="Close execution logs"><X /></Button>}
      </div>
      {selectedNode && (
        <div className="border-b bg-secondary/40 px-4 py-3">
          <div className="flex items-center gap-2"><span className="truncate text-xs font-medium">{selectedNode.label}</span><Badge variant="secondary">{selectedNode.kind}</Badge><Button variant="ghost" size="sm" className="ml-auto h-6 px-2 text-[10px]" onClick={onClearNode}>Show all</Button></div>
          <p className="mt-1 truncate font-mono text-[10px] text-muted-foreground">{selectedNode.id}</p>
          <p className="mt-1 line-clamp-2 text-[10px] leading-4 text-muted-foreground">{selectedNode.summary}</p>
        </div>
      )}
      <div ref={scrollRef} className="min-h-0 flex-1 overflow-auto">
        {visibleEvents.length === 0 && <div className="flex h-full min-h-40 items-center justify-center p-6 text-center text-sm text-muted-foreground">{selectedNode ? "No events for this node yet." : "Waiting for execution events…"}</div>}
        {visibleEvents.map((event, index) => {
          const details = eventDetails(event);
          const nodeId = workflowEventNodeId(event, knownNodeIds);
          return (
            <article key={event.sequence} className="border-b px-4 py-3 text-xs last:border-b-0">
              <div className="flex items-center gap-2">
                <span className="font-mono text-[10px] text-muted-foreground">#{event.sequence}</span>
                <span className="min-w-0 flex-1 truncate font-medium" title={event.event_type}>{event.event_type.replaceAll("_", " ")}</span>
                <time className="shrink-0 text-[10px] text-muted-foreground">{logTime(event.observed_at)}</time>
              </div>
              <div className="mt-1.5 flex flex-wrap items-center gap-1.5">
                {nodeId && <Badge variant="outline" className="max-w-full truncate font-mono text-[9px]">{nodeId}</Badge>}
                {details.duration && <span className="text-[10px] text-muted-foreground">{details.duration}</span>}
              </div>
              {details.message && <p className="mt-2 whitespace-pre-wrap break-words leading-5 text-muted-foreground">{details.message}</p>}
              {details.output && <pre className="mt-2 max-h-52 overflow-auto whitespace-pre-wrap break-words rounded-md bg-green-500/5 p-2 font-mono text-[10px] leading-4 text-foreground">{details.output}</pre>}
              {details.error && <pre className="mt-2 max-h-52 overflow-auto whitespace-pre-wrap break-words rounded-md bg-red-500/10 p-2 font-mono text-[10px] leading-4 text-red-700 dark:text-red-300">{details.error}</pre>}
              <details className="mt-2" open={index === visibleEvents.length - 1}>
                <summary className="cursor-pointer text-[10px] font-medium text-muted-foreground hover:text-foreground">Full event payload</summary>
                <pre className="mt-2 max-h-96 overflow-auto whitespace-pre-wrap break-words rounded-md bg-background p-2 font-mono text-[10px] leading-4 text-muted-foreground">{JSON.stringify(event.payload, null, 2)}</pre>
              </details>
            </article>
          );
        })}
      </div>
    </section>
  );
}
