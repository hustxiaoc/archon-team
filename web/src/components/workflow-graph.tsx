import { useEffect, useMemo, useRef, useState, type RefObject } from "react";
import dagre from "@dagrejs/dagre";
import {
  Background,
  ControlButton,
  Controls,
  Handle,
  MarkerType,
  MiniMap,
  Panel,
  Position,
  ReactFlow,
  useReactFlow,
  type Edge,
  type Node,
  type NodeProps,
} from "@xyflow/react";
import {
  AlertTriangle,
  Bot,
  CircleHelp,
  Clock,
  FileCode2,
  GitBranch,
  Network,
  Octagon,
  Repeat,
  SquareTerminal,
  type LucideIcon,
} from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { cn } from "@/lib/utils";
import {
  parseWorkflowGraph,
  type WorkflowGraphModel,
  type WorkflowGraphNode,
  type WorkflowNodeKind,
  type WorkflowNodeState,
} from "@/lib/workflow-graph";

const nodeWidth = 240;
const nodeHeight = 112;

type WorkflowFlowData = Record<string, unknown> & {
  graphNode: WorkflowGraphNode;
  state?: WorkflowNodeState;
  showState: boolean;
};
type WorkflowFlowNode = Node<WorkflowFlowData, "workflow">;

const kindIcons: Record<WorkflowNodeKind, LucideIcon> = {
  prompt: Bot,
  command: Bot,
  bash: SquareTerminal,
  script: FileCode2,
  loop: Repeat,
  loop_group: Repeat,
  approval: Clock,
  wait: Clock,
  cancel: Octagon,
  include: GitBranch,
  workflow: Network,
  unknown: CircleHelp,
};

const kindLabels: Record<WorkflowNodeKind, string> = {
  prompt: "Prompt",
  command: "Command",
  bash: "Bash",
  script: "Script",
  loop: "Loop",
  loop_group: "Loop group",
  approval: "Approval",
  wait: "Wait",
  cancel: "Cancel",
  include: "Include",
  workflow: "Child workflow",
  unknown: "Unknown",
};

const stateStyles: Record<WorkflowNodeState, string> = {
  pending: "border-border bg-card",
  running: "border-blue-500 bg-blue-500/5 shadow-md shadow-blue-500/10",
  completed: "border-green-600 bg-green-500/5",
  failed: "border-red-600 bg-red-500/5",
  skipped: "border-dashed border-muted-foreground bg-muted/40 opacity-75",
  waiting: "border-violet-500 bg-violet-500/5",
  cancelled: "border-orange-500 bg-orange-500/5",
};

const stateBadgeStyles: Record<WorkflowNodeState, string> = {
  pending: "bg-muted text-muted-foreground",
  running: "bg-blue-500/15 text-blue-700 dark:text-blue-300",
  completed: "bg-green-500/15 text-green-700 dark:text-green-300",
  failed: "bg-red-500/15 text-red-700 dark:text-red-300",
  skipped: "bg-muted text-muted-foreground",
  waiting: "bg-violet-500/15 text-violet-700 dark:text-violet-300",
  cancelled: "bg-orange-500/15 text-orange-700 dark:text-orange-300",
};

function FullscreenIcon() {
  return (
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 30">
      <path d="M3.692 4.63c0-.53.4-.938.939-.938h5.215V0H4.708C2.13 0 0 2.054 0 4.63v5.216h3.692V4.631zM27.354 0h-5.2v3.692h5.17c.53 0 .984.4.984.939v5.215H32V4.631A4.624 4.624 0 0027.354 0zm.954 24.83c0 .532-.4.94-.939.94h-5.215v3.768h5.215c2.577 0 4.631-2.13 4.631-4.707v-5.139h-3.692v5.139zm-23.677.94c-.531 0-.939-.4-.939-.94v-5.138H0v5.139c0 2.577 2.13 4.707 4.708 4.707h5.138V25.77H4.631z" />
    </svg>
  );
}

function WorkflowNode({ data, selected }: NodeProps<WorkflowFlowNode>) {
  const { graphNode, state = "pending", showState } = data;
  const Icon = kindIcons[graphNode.kind];
  return (
    <div className={cn("h-28 w-60 rounded-xl border bg-card p-3 text-card-foreground shadow-sm transition-colors", stateStyles[state], selected && "ring-2 ring-ring ring-offset-2 ring-offset-background")}>
      <Handle type="target" position={Position.Top} className="size-2 opacity-0" isConnectable={false} />
      <div className="flex items-center gap-2">
        <div className="flex size-7 shrink-0 items-center justify-center rounded-md bg-secondary"><Icon className="size-3.5 text-muted-foreground" /></div>
        <div className="min-w-0 flex-1"><div className="truncate text-sm font-medium" title={graphNode.label}>{graphNode.label}</div><div className="truncate font-mono text-[10px] text-muted-foreground">{graphNode.id}</div></div>
        {showState && <span className={cn("rounded-full px-2 py-0.5 text-[9px] font-medium capitalize", stateBadgeStyles[state])}>{state}</span>}
      </div>
      <div className="mt-2 flex items-center gap-1.5"><Badge variant="secondary" className="text-[9px]">{kindLabels[graphNode.kind]}</Badge>{graphNode.condition && <Badge variant="outline" className="text-[9px]">Conditional</Badge>}</div>
      <p className="mt-1.5 truncate text-[10px] text-muted-foreground" title={graphNode.summary}>{graphNode.summary}</p>
      <Handle type="source" position={Position.Bottom} className="size-2 opacity-0" isConnectable={false} />
    </div>
  );
}

const nodeTypes = { workflow: WorkflowNode };

function layoutGraph(model: WorkflowGraphModel, nodeStates: Record<string, WorkflowNodeState>, showState: boolean) {
  const layout = new dagre.graphlib.Graph().setDefaultEdgeLabel(() => ({}));
  layout.setGraph({ rankdir: "TB", nodesep: 44, ranksep: 72, marginx: 28, marginy: 28 });
  model.nodes.forEach((node) => layout.setNode(node.id, { width: nodeWidth, height: nodeHeight }));
  model.edges.forEach((edge) => layout.setEdge(edge.source, edge.target));
  dagre.layout(layout);
  const nodes: WorkflowFlowNode[] = model.nodes.map((graphNode) => {
    const position = layout.node(graphNode.id);
    return {
      id: graphNode.id,
      type: "workflow",
      position: { x: position.x - nodeWidth / 2, y: position.y - nodeHeight / 2 },
      data: { graphNode, state: nodeStates[graphNode.id] ?? "pending", showState },
    };
  });
  const edges: Edge[] = model.edges.map((edge) => ({
    ...edge,
    type: "smoothstep",
    animated: showState && nodeStates[edge.target] === "running",
    markerEnd: { type: MarkerType.ArrowClosed, width: 16, height: 16, color: "var(--muted-foreground)" },
    style: { stroke: "var(--muted-foreground)", strokeWidth: 1.4 },
  }));
  return { nodes, edges };
}

function FitViewOnStructureChange({ signature, containerRef }: { signature: string; containerRef: RefObject<HTMLDivElement | null> }) {
  const { fitView } = useReactFlow();
  useEffect(() => {
    const container = containerRef.current;
    if (!container) return;
    let frame = 0;
    const fit = () => {
      window.cancelAnimationFrame(frame);
      frame = window.requestAnimationFrame(() => {
        void fitView({ padding: 0.18, maxZoom: 1, duration: 150 });
      });
    };
    fit();
    const observer = new ResizeObserver(fit);
    observer.observe(container);
    return () => {
      observer.disconnect();
      window.cancelAnimationFrame(frame);
    };
  }, [signature, fitView, containerRef]);
  return null;
}

function NodeDetails({ node, state }: { node: WorkflowGraphNode; state?: WorkflowNodeState }) {
  return (
    <Panel position="top-right" className="m-3 w-64 rounded-lg border bg-card/95 p-3 shadow-lg backdrop-blur">
      <div className="flex items-center gap-2"><span className="truncate text-sm font-medium">{node.label}</span><Badge variant="secondary">{kindLabels[node.kind]}</Badge></div>
      {state && <div className={cn("mt-2 inline-flex rounded-full px-2 py-0.5 text-[10px] font-medium capitalize", stateBadgeStyles[state])}>{state}</div>}
      <p className="mt-2 text-xs leading-5 text-muted-foreground">{node.summary}</p>
      <div className="mt-3 text-[10px] font-medium uppercase tracking-wider text-muted-foreground">Depends on</div>
      <div className="mt-1 flex flex-wrap gap-1">{node.dependsOn.length > 0 ? node.dependsOn.map((id) => <Badge key={id} variant="outline" className="font-mono text-[9px]">{id}</Badge>) : <span className="text-xs text-muted-foreground">Entry node</span>}</div>
      {node.condition && <div className="mt-3"><div className="text-[10px] font-medium uppercase tracking-wider text-muted-foreground">Condition</div><code className="mt-1 block break-words text-[10px] leading-4">{node.condition}</code></div>}
      {node.triggerRule && <div className="mt-2 text-[10px] text-muted-foreground">Trigger rule: {node.triggerRule}</div>}
    </Panel>
  );
}

export function WorkflowGraph({
  definition,
  nodeStates,
  height = 460,
  showNodeDetails = true,
  fitViewKey,
  emptyMessage = "No workflow nodes to display.",
  className,
  onNodeSelect,
}: {
  definition: string;
  nodeStates?: Record<string, WorkflowNodeState>;
  height?: number | "100%";
  showNodeDetails?: boolean;
  fitViewKey?: string | number | boolean;
  emptyMessage?: string;
  className?: string;
  onNodeSelect?: (nodeId: string | undefined) => void;
}) {
  const model = useMemo(() => parseWorkflowGraph(definition), [definition]);
  const containerRef = useRef<HTMLDivElement>(null);
  const [selectedNodeId, setSelectedNodeId] = useState<string>();
  const [isFullscreen, setIsFullscreen] = useState(false);
  const states = useMemo(() => nodeStates ?? {}, [nodeStates]);
  const structureSignature = useMemo(
    () => JSON.stringify([model.nodes.map((node) => node.id), model.edges.map((edge) => edge.id), fitViewKey, isFullscreen]),
    [model.nodes, model.edges, fitViewKey, isFullscreen],
  );
  const { nodes, edges } = useMemo(() => layoutGraph(model, states, nodeStates !== undefined), [model, states, nodeStates]);
  const displayNodes = useMemo(() => nodes.map((node) => ({ ...node, selected: node.id === selectedNodeId })), [nodes, selectedNodeId]);
  const selectedNode = model.nodes.find((node) => node.id === selectedNodeId);

  useEffect(() => setSelectedNodeId(undefined), [definition]);

  useEffect(() => {
    const updateFullscreenState = () => setIsFullscreen(document.fullscreenElement === containerRef.current);
    document.addEventListener("fullscreenchange", updateFullscreenState);
    return () => document.removeEventListener("fullscreenchange", updateFullscreenState);
  }, []);

  async function toggleFullscreen() {
    if (document.fullscreenElement) {
      await document.exitFullscreen();
    } else {
      await containerRef.current?.requestFullscreen();
    }
  }

  function selectNode(nodeId: string | undefined) {
    setSelectedNodeId(nodeId);
    onNodeSelect?.(nodeId);
  }

  return (
    <div ref={containerRef} className={cn("workflow-graph flex flex-col overflow-hidden rounded-lg border bg-background", className)}>
      {model.issues.length > 0 && (
        <div className="max-h-28 space-y-1 overflow-auto border-b bg-amber-500/5 px-3 py-2 text-xs text-amber-800 dark:text-amber-300">
          {model.issues.map((issue, index) => <div key={`${issue.message}-${index}`} className="flex items-start gap-2"><AlertTriangle className="mt-0.5 size-3.5 shrink-0" /><span>{issue.message}</span></div>)}
        </div>
      )}
      <div style={{ height: height === "100%" ? undefined : height }} className={cn("relative", height === "100%" && "h-full min-h-0 flex-1")}>
        {model.nodes.length === 0 ? (
          <div className="flex h-full items-center justify-center p-6 text-center text-sm text-muted-foreground">{model.issues.length > 0 ? "Fix the YAML errors to display the graph." : emptyMessage}</div>
        ) : (
          <ReactFlow
            nodes={displayNodes}
            edges={edges}
            nodeTypes={nodeTypes}
            nodesDraggable={false}
            nodesConnectable={false}
            edgesFocusable={false}
            deleteKeyCode={null}
            fitView
            fitViewOptions={{ padding: 0.18, maxZoom: 1 }}
            minZoom={0.15}
            maxZoom={1.75}
            onNodeClick={(_, node) => selectNode(node.id)}
            onPaneClick={() => selectNode(undefined)}
            aria-label="Read-only workflow dependency graph"
          >
            <FitViewOnStructureChange signature={structureSignature} containerRef={containerRef} />
            <Background gap={20} size={1} color="var(--border)" />
            <Controls showInteractive={false} showFitView={false}>
              <ControlButton className="react-flow__controls-fitview" onClick={() => void toggleFullscreen()} title={isFullscreen ? "Exit fullscreen" : "View graph fullscreen"} aria-label={isFullscreen ? "Exit fullscreen" : "View graph fullscreen"}>
                <FullscreenIcon />
              </ControlButton>
            </Controls>
            <MiniMap className="hidden sm:block" pannable zoomable nodeColor="var(--secondary)" maskColor="var(--background)" />
            <Panel position="top-left" className="m-3 rounded-md border bg-card/90 px-2.5 py-1.5 text-[10px] text-muted-foreground backdrop-blur">Read-only DAG · {model.nodes.length} nodes · {model.edges.length} dependencies</Panel>
            {showNodeDetails && selectedNode && <NodeDetails node={selectedNode} state={nodeStates ? states[selectedNode.id] ?? "pending" : undefined} />}
          </ReactFlow>
        )}
      </div>
    </div>
  );
}

export default WorkflowGraph;
