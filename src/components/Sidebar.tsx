import { cn } from "@/lib/utils";

export type PageKey = "repos" | "minio" | "logs" | "health" | "setup" | "settings";

const NAV: { key: PageKey; label: string; hint: string }[] = [
  { key: "repos", label: "Repositories", hint: "fleet view" },
  { key: "minio", label: "MinIO", hint: "upload target" },
  { key: "logs", label: "Logs", hint: "run output" },
  { key: "health", label: "Health", hint: "doctor" },
  { key: "setup", label: "Setup", hint: "dependencies" },
  { key: "settings", label: "Settings", hint: "config" },
];

interface Props {
  active: PageKey;
  onNavigate: (key: PageKey) => void;
  engine: string | null;
}

export function Sidebar({ active, onNavigate, engine }: Props) {
  return (
    <aside className="flex w-60 shrink-0 flex-col border-r border-zinc-800 bg-zinc-900/40">
      <div className="flex items-center gap-2 px-5 py-5">
        <div className="flex h-8 w-8 items-center justify-center rounded-md bg-emerald-500/15 text-sm font-bold text-emerald-400">
          ij
        </div>
        <div className="leading-tight">
          <div className="text-sm font-semibold">ijsi-desktop</div>
          <div className="text-xs text-zinc-500">shared indexes</div>
        </div>
      </div>
      <nav className="mt-2 flex flex-col gap-1 px-3">
        {NAV.map((item) => (
          <button
            key={item.key}
            onClick={() => onNavigate(item.key)}
            className={cn(
              "flex items-center justify-between rounded-md px-3 py-2 text-left text-sm transition-colors",
              active === item.key
                ? "bg-zinc-800 text-zinc-100"
                : "text-zinc-400 hover:bg-zinc-800/50",
            )}
          >
            <span>{item.label}</span>
            <span className="text-[10px] uppercase tracking-wide text-zinc-600">{item.hint}</span>
          </button>
        ))}
      </nav>
      <div className="mt-auto px-5 py-4 text-xs text-zinc-600">
        {engine ? `engine ${engine}` : "connecting to engine..."}
      </div>
    </aside>
  );
}
