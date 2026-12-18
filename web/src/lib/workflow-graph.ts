import { parseDocument } from "yaml";

export const workflowNodeKinds = [
  "prompt",
  "command",
  "bash",
  "script",
  "loop",
  "loop_group",
  "approval",
  "wait",
  "cancel",
  "include",
  "workflow",
] as const;

export type WorkflowNodeKind = typeof workflowNodeKinds[number] | "unknown";
export type WorkflowNodeState = "pending" | "running" | "completed" | "failed" | "skipped" | "waiting" | "cancelled";

export interface WorkflowGraphNode {
  id: string;
  label: string;
  kind: WorkflowNodeKind;
  summary: string;
  dependsOn: string[];
  condition?: string;
  triggerRule?: string;
}

export interface WorkflowGraphEdge {
  id: string;
  source: string;
  target: string;
}

export interface WorkflowGraphIssue {
  message: string;
  nodeId?: string;
}

export interface WorkflowGraphModel {
  nodes: WorkflowGraphNode[];
  edges: WorkflowGraphEdge[];
  issues: WorkflowGraphIssue[];
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function stringValue(value: unknown): string | undefined {
  return typeof value === "string" && value.trim() ? value.trim() : undefined;
}

function summarize(node: Record<string, unknown>, kind: WorkflowNodeKind): string {
  if (kind === "command") return `Command: ${stringValue(node.command) ?? "Unnamed"}`;
  if (kind === "include") return `Include: ${stringValue(node.include) ?? "Unnamed"}`;
  if (kind === "workflow") return `Child workflow: ${stringValue(node.workflow) ?? "Unnamed"}`;
  if (kind === "wait" && isRecord(node.wait)) {
    return stringValue(node.wait.attention) ?? stringValue(node.wait.event) ?? "Durable wait";
  }
  if ((kind === "loop" || kind === "loop_group") && isRecord(node[kind])) {
    const maximum = node[kind].max_iterations;
    return typeof maximum === "number" ? `Maximum ${maximum} iterations` : "Iterative execution";
  }
  const value = node[kind];
  if (typeof value === "string") {
    const firstLine = value.split("\n").map((line) => line.trim()).find(Boolean) ?? "Configured";
    return firstLine.length > 100 ? `${firstLine.slice(0, 97)}…` : firstLine;
  }
  return stringValue(node.description) ?? "Configured node";
}

function detectCycle(nodes: WorkflowGraphNode[], edges: WorkflowGraphEdge[]): boolean {
  const indegree = new Map(nodes.map((node) => [node.id, 0]));
  const outgoing = new Map(nodes.map((node) => [node.id, [] as string[]]));
  for (const edge of edges) {
    indegree.set(edge.target, (indegree.get(edge.target) ?? 0) + 1);
    outgoing.get(edge.source)?.push(edge.target);
  }
  const queue = nodes.filter((node) => indegree.get(node.id) === 0).map((node) => node.id);
  let visited = 0;
  for (let index = 0; index < queue.length; index += 1) {
    visited += 1;
    for (const target of outgoing.get(queue[index]) ?? []) {
      const next = (indegree.get(target) ?? 0) - 1;
      indegree.set(target, next);
      if (next === 0) queue.push(target);
    }
  }
  return visited !== nodes.length;
}

export function parseWorkflowGraph(source: string): WorkflowGraphModel {
  const document = parseDocument(source, { prettyErrors: true, uniqueKeys: true });
  const issues: WorkflowGraphIssue[] = document.errors.map((error) => ({ message: error.message }));
  if (document.errors.length > 0) return { nodes: [], edges: [], issues };
  const value = document.toJS() as unknown;
  if (!isRecord(value)) {
    return { nodes: [], edges: [], issues: [{ message: "Workflow YAML must contain a top-level mapping." }] };
  }
  if (!Array.isArray(value.nodes)) {
    return { nodes: [], edges: [], issues: [{ message: "Workflow YAML must contain a nodes array." }] };
  }

  const nodes: WorkflowGraphNode[] = [];
  const knownIds = new Set<string>();
  const pendingDependencies: { nodeId: string; dependsOn: string[] }[] = [];
  value.nodes.forEach((entry: unknown, index: number) => {
    if (!isRecord(entry)) {
      issues.push({ message: `Node ${index + 1} must be a mapping.` });
      return;
    }
    const id = stringValue(entry.id);
    if (!id) {
      issues.push({ message: `Node ${index + 1} is missing a valid id.` });
      return;
    }
    if (knownIds.has(id)) {
      issues.push({ nodeId: id, message: `Duplicate node id: ${id}.` });
      return;
    }
    knownIds.add(id);
    const declaredKinds = workflowNodeKinds.filter((kind) => entry[kind] !== undefined);
    if (declaredKinds.length !== 1) {
      issues.push({
        nodeId: id,
        message: declaredKinds.length === 0
          ? `Node ${id} has no recognized node type.`
          : `Node ${id} declares multiple node types: ${declaredKinds.join(", ")}.`,
      });
    }
    const kind: WorkflowNodeKind = declaredKinds.length === 1 ? declaredKinds[0] : "unknown";
    let dependsOn: string[] = [];
    if (entry.depends_on !== undefined) {
      if (!Array.isArray(entry.depends_on) || entry.depends_on.some((dependency) => typeof dependency !== "string")) {
        issues.push({ nodeId: id, message: `Node ${id} has an invalid depends_on array.` });
      } else {
        dependsOn = [...new Set(entry.depends_on as string[])];
      }
    }
    const display = isRecord(entry.display) ? entry.display : undefined;
    nodes.push({
      id,
      label: stringValue(display?.label) ?? id,
      kind,
      summary: summarize(entry, kind),
      dependsOn,
      condition: stringValue(entry.when),
      triggerRule: stringValue(entry.trigger_rule),
    });
    pendingDependencies.push({ nodeId: id, dependsOn });
  });

  const edges: WorkflowGraphEdge[] = [];
  for (const { nodeId, dependsOn } of pendingDependencies) {
    for (const source of dependsOn) {
      if (!knownIds.has(source)) {
        issues.push({ nodeId, message: `Node ${nodeId} depends on missing node ${source}.` });
        continue;
      }
      if (source === nodeId) {
        issues.push({ nodeId, message: `Node ${nodeId} cannot depend on itself.` });
        continue;
      }
      edges.push({ id: `${source}->${nodeId}`, source, target: nodeId });
    }
  }
  if (nodes.length > 0 && detectCycle(nodes, edges)) {
    issues.push({ message: "The workflow contains a dependency cycle." });
  }
  return { nodes, edges, issues };
}
