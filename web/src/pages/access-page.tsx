import { useState, type FormEvent } from "react";
import { GitBranch, KeyRound } from "lucide-react";
import { auth } from "@/lib/api";
import { Button } from "@/components/ui/button";
import { ThemeToggle } from "@/components/theme-toggle";
import type { Theme } from "@/lib/theme";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";

export function AccessPage({ onAccess, theme, onToggleTheme }: { onAccess: () => void; theme: Theme; onToggleTheme: () => void }) {
  const [token, setToken] = useState("");
  function submit(event: FormEvent) {
    event.preventDefault();
    auth.set(token);
    onAccess();
  }
  return (
    <main className="relative flex min-h-screen items-center justify-center bg-background p-6">
      <ThemeToggle theme={theme} onToggle={onToggleTheme} className="absolute right-6 top-6 text-muted-foreground" />
      <Card className="w-full max-w-md">
        <CardHeader className="items-center text-center"><div className="mb-3 flex size-11 items-center justify-center rounded-xl bg-primary text-primary-foreground"><GitBranch /></div><CardTitle className="text-xl">Archon Team</CardTitle><CardDescription>Enter the console API token to access team operations.</CardDescription></CardHeader>
        <CardContent><form onSubmit={submit} className="space-y-4"><div className="space-y-2"><Label htmlFor="token">Console API token</Label><Input id="token" type="password" value={token} onChange={(event) => setToken(event.target.value)} autoFocus required /></div><Button className="w-full" type="submit"><KeyRound />Open console</Button></form></CardContent>
      </Card>
    </main>
  );
}
