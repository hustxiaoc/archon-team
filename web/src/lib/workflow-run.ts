import type { RunEvent } from "@/lib/api";
import type { WorkflowNodeState } from "@/lib/workflow-graph";

const eventStates: Record<string, WorkflowNodeState> = {
  node_start: "running",
  node_started: "running",
  node_running: "running",
  node_retry_scheduled: "running",
  node_complete: "completed",
  node_completed: "completed",
  node_fail: "failed",
  node_failed: "failed",
  node_skip: "skipped",
  node_skipped: "skipped",
  node_cancel: "cancelled",
  node_cancelled: "cancelled",
  node_wait: "waiting",
  node_waiting: "waiting",
  wait_started: "waiting",
  approval_requested: "waiting",
  attention_requested: "waiting",
  loop_iteration_started: "running",
  loop_iteration_failed: "failed",
};

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function recordsFor(event: RunEvent): Record<string, unknown>[] {
  if (!isRecord(event.payload)) return [];
  const records = [event.payload];
  if (isRecord(event.payload.data)) records.push(event.payload.data);
  if (isRecord(event.payload.node)) records.push(event.payload.node);
  return records;
}

function nodeId(records: Record<string, unknown>[]): string | undefined {
  for (const record of records) {
    for (const key of ["node_id", "nodeId", "step", "step_name"]) {
      if (typeof record[key] === "string" && record[key]) return record[key];
    }
  }
  return undefined;
}

function declaredState(record: Record<string, unknown>): WorkflowNodeState | undefined {
  const value = record.state;
  return typeof value === "string" && ["pending", "running", "completed", "failed", "skipped", "waiting", "cancelled"].includes(value)
    ? value as WorkflowNodeState
    : undefined;
}

function matchingNodeId(rawId: string, knownIds: string[]): string | undefined {
  if (knownIds.includes(rawId)) return rawId;
  return knownIds
    .filter((id) => rawId.startsWith(`${id}.`) || rawId.startsWith(`${id}__`))
    .sort((left, right) => right.length - left.length)[0];
}

export function workflowEventNodeId(event: RunEvent, knownNodeIds: string[]): string | undefined {
  const rawId = nodeId(recordsFor(event));
  return rawId ? matchingNodeId(rawId, knownNodeIds) : undefined;
}

export function deriveWorkflowNodeStates(events: RunEvent[], knownNodeIds: string[]): Record<string, WorkflowNodeState> {
  const states: Record<string, WorkflowNodeState> = {};
  const apply = (rawId: string | undefined, state: WorkflowNodeState | undefined) => {
    if (!rawId || !state) return;
    const id = matchingNodeId(rawId, knownNodeIds);
    if (id) states[id] = state;
  };

  for (const event of [...events].sort((left, right) => left.sequence - right.sequence)) {
    const records = recordsFor(event);
    apply(nodeId(records), declaredState(records[0] ?? {}) ?? eventStates[event.event_type]);
    for (const record of records) {
      if (!Array.isArray(record.nodes)) continue;
      for (const node of record.nodes) {
        if (!isRecord(node)) continue;
        const rawId = typeof node.node_id === "string" ? node.node_id : typeof node.nodeId === "string" ? node.nodeId : undefined;
        apply(rawId, declaredState(node));
      }
    }
  }
  return states;
}
