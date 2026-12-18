import { Activity, FileCode2, GitBranch, LogOut, Server, Workflow } from "lucide-react";
import { NavLink, Outlet, useLocation } from "react-router-dom";
import { auth } from "@/lib/api";
import { Button } from "@/components/ui/button";
import { ThemeToggle } from "@/components/theme-toggle";
import type { Theme } from "@/lib/theme";
import { cn } from "@/lib/utils";

const navigation = [
  { to: "/", label: "Overview", icon: Activity, end: true },
  { to: "/workflows", label: "Workflows", icon: FileCode2 },
  { to: "/runs", label: "Workflow runs", icon: Workflow },
  { to: "/workers", label: "Workers", icon: Server },
];

export function Layout({ onLogout, theme, onToggleTheme }: { onLogout: () => void; theme: Theme; onToggleTheme: () => void }) {
  const location = useLocation();
  const runDetail = /^\/runs\/[^/]+$/.test(location.pathname);
  const wideWorkspace = runDetail || location.pathname === "/workflows";
  return (
    <div className="min-h-screen bg-background">
      <aside className="fixed inset-y-0 left-0 hidden w-64 flex-col border-r bg-secondary/45 p-5 md:flex">
        <div className="flex items-center gap-3 px-2 py-3">
          <div className="flex size-9 items-center justify-center rounded-lg bg-primary text-primary-foreground"><GitBranch className="size-5" /></div>
          <div><div className="font-semibold">Archon Team</div><div className="text-xs text-muted-foreground">Distributed workflows</div></div>
        </div>
        <nav className="mt-8 space-y-1">
          {navigation.map(({ to, label, icon: Icon, end }) => (
            <NavLink key={to} to={to} end={end} className={({ isActive }) => cn("flex items-center gap-3 rounded-md px-3 py-2 text-sm text-muted-foreground transition-colors hover:bg-secondary hover:text-foreground", isActive && "bg-accent text-accent-foreground hover:bg-accent hover:text-accent-foreground")}>
              <Icon className="size-4" />{label}
            </NavLink>
          ))}
        </nav>
        <div className="mt-auto flex items-center justify-between gap-2">
          <ThemeToggle theme={theme} onToggle={onToggleTheme} className="justify-start text-muted-foreground" />
          <Button variant="ghost" size="sm" className="justify-start text-muted-foreground" onClick={() => { auth.clear(); onLogout(); }}><LogOut />Sign out</Button>
        </div>
      </aside>
      <main className="min-h-screen md:pl-64"><div className={cn("mx-auto p-6 md:p-10", wideWorkspace ? "max-w-none md:p-6" : "max-w-7xl")}><Outlet /></div></main>
    </div>
  );
}
