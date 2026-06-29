import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { cn } from "@/lib/utils";

type AppInfo = { name: string; version: string; engine: string };

const NAV = [
  { key: "repos", label: "Repositories", hint: "fleet view", active: true },
  { key: "minio", label: "MinIO", hint: "upload target", active: false },
  { key: "logs", label: "Logs", hint: "run output", active: false },
  { key: "health", label: "Health", hint: "doctor", active: false },
  { key: "settings", label: "Settings", hint: "config", active: false },
];

function App() {
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    invoke<AppInfo>("app_info")
      .then(setInfo)
      .catch((e) => setError(String(e)));
  }, []);

  return (
    <div className="flex h-full w-full bg-zinc-950 text-zinc-100">
      {/* Sidebar: previews the real app shell that pages fill in during M1+. */}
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
            <div
              key={item.key}
              className={cn(
                "flex items-center justify-between rounded-md px-3 py-2 text-sm",
                item.active
                  ? "bg-zinc-800 text-zinc-100"
                  : "text-zinc-400 hover:bg-zinc-800/50",
              )}
            >
              <span>{item.label}</span>
              {!item.active && (
                <span className="rounded bg-zinc-800 px-1.5 py-0.5 text-[10px] uppercase tracking-wide text-zinc-500">
                  soon
                </span>
              )}
            </div>
          ))}
        </nav>
        <div className="mt-auto px-5 py-4 text-xs text-zinc-600">
          {info ? `engine ${info.engine}` : "connecting to engine..."}
        </div>
      </aside>

      {/* Main content. */}
      <main className="flex flex-1 flex-col overflow-auto">
        <header className="flex items-center justify-between border-b border-zinc-800 px-8 py-5">
          <div>
            <h1 className="text-lg font-semibold">Repositories</h1>
            <p className="text-sm text-zinc-500">
              Manage JetBrains shared indexes across your repository fleet.
            </p>
          </div>
        </header>

        <section className="flex flex-1 items-center justify-center p-8">
          <div className="w-full max-w-xl rounded-xl border border-zinc-800 bg-zinc-900/40 p-8 text-center">
            <h2 className="text-xl font-semibold">Foundation ready</h2>
            <p className="mt-2 text-sm text-zinc-400">
              The Tauri shell, Rust engine workspace, and React UI are wired together. The
              fleet view, indexing pipeline, upload, and PR flow arrive milestone by milestone.
            </p>

            <div className="mt-6 rounded-lg border border-zinc-800 bg-zinc-950 p-4 text-left text-sm">
              {error ? (
                <p className="text-red-400">Engine bridge error: {error}</p>
              ) : info ? (
                <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1">
                  <dt className="text-zinc-500">App</dt>
                  <dd className="text-zinc-200">
                    {info.name} v{info.version}
                  </dd>
                  <dt className="text-zinc-500">Engine</dt>
                  <dd className="text-zinc-200">{info.engine}</dd>
                  <dt className="text-zinc-500">Bridge</dt>
                  <dd className="text-emerald-400">connected</dd>
                </dl>
              ) : (
                <p className="text-zinc-500">Calling the Rust engine...</p>
              )}
            </div>
          </div>
        </section>
      </main>
    </div>
  );
}

export default App;
