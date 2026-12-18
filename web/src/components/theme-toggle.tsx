import { Moon, Sun } from "lucide-react";
import type { Theme } from "@/lib/theme";
import { Button } from "@/components/ui/button";

export function ThemeToggle({ theme, onToggle, className }: { theme: Theme; onToggle: () => void; className?: string }) {
  const nextTheme = theme === "dark" ? "light" : "dark";
  const Icon = theme === "dark" ? Sun : Moon;
  return (
    <Button variant="ghost" size="sm" className={className} onClick={onToggle} aria-label={`Switch to ${nextTheme} mode`} title={`Switch to ${nextTheme} mode`}>
      <Icon />{nextTheme === "light" ? "Light mode" : "Dark mode"}
    </Button>
  );
}
