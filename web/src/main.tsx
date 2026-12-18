import { useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { BrowserRouter, Navigate, Route, Routes } from "react-router-dom";
import { Layout } from "@/components/layout";
import { auth } from "@/lib/api";
import { useTheme } from "@/lib/theme";
import { AccessPage } from "@/pages/access-page";
import { OverviewPage } from "@/pages/overview-page";
import { RunDetailPage } from "@/pages/run-detail-page";
import { RunsPage } from "@/pages/runs-page";
import { WorkersPage } from "@/pages/workers-page";
import { WorkflowsPage } from "@/pages/workflows-page";
import "./index.css";

function App() {
  const { theme, toggleTheme } = useTheme();
  const [authenticated, setAuthenticated] = useState(() => auth.get() !== null);
  useEffect(() => {
    const unauthorized = () => setAuthenticated(false);
    window.addEventListener("archon-team:unauthorized", unauthorized);
    return () => window.removeEventListener("archon-team:unauthorized", unauthorized);
  }, []);
  if (!authenticated) return <AccessPage onAccess={() => setAuthenticated(true)} theme={theme} onToggleTheme={toggleTheme} />;
  return (
    <BrowserRouter>
      <Routes>
        <Route element={<Layout onLogout={() => setAuthenticated(false)} theme={theme} onToggleTheme={toggleTheme} />}>
          <Route index element={<OverviewPage />} />
          <Route path="workflows" element={<WorkflowsPage />} />
          <Route path="runs" element={<RunsPage />} />
          <Route path="runs/:id" element={<RunDetailPage />} />
          <Route path="workers" element={<WorkersPage />} />
          <Route path="*" element={<Navigate to="/" replace />} />
        </Route>
      </Routes>
    </BrowserRouter>
  );
}

createRoot(document.getElementById("root")!).render(<App />);
