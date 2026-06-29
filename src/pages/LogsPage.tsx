import { useEffect, useState } from "react";
import { ipc, type LogFile } from "@/lib/ipc";
import { Button } from "@/components/ui/Button";
import { cn } from "@/lib/utils";

function formatTime(secs: number): string {
  if (!secs) return "";
  return new Date(secs * 1000).toLocaleString();
}

function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function LogsPage() {
  const [files, setFiles] = useState<LogFile[] | null>(null);
  const [active, setActive] = useState<LogFile | null>(null);
  const [content, setContent] = useState("");
  const [error, setError] = useState<string | null>(null);

  async function load() {
    setError(null);
    try {
      setFiles(await ipc.listLogs());
    } catch (e) {
      setError(String(e));
    }
  }

  useEffect(() => {
    void load();
  }, []);

  async function open(f: LogFile) {
    setActive(f);
    try {
      setContent(await ipc.readLog(f.path));
    } catch (e) {
      setContent(`Error reading log: ${e}`);
    }
  }

  return (
    <div className="flex h-full flex-col">
      <header className="flex items-center justify-between border-b border-zinc-800 px-8 py-5">
        <div>
          <h1 className="text-lg font-semibold">Logs</h1>
          <p className="text-sm text-zinc-500">Output captured from each indexing run.</p>
        </div>
        <Button onClick={() => void load()}>Reload</Button>
      </header>

      <div className="flex min-h-0 flex-1">
        <div className="w-80 shrink-0 overflow-auto border-r border-zinc-800">
          {error ? (
            <p className="p-4 text-sm text-red-300">{error}</p>
          ) : !files ? (
            <p className="p-4 text-sm text-zinc-500">Loading...</p>
          ) : files.length === 0 ? (
            <p className="p-4 text-sm text-zinc-500">No logs yet. Run a refresh.</p>
          ) : (
            <ul>
              {files.map((f) => (
                <li key={f.path}>
                  <button
                    onClick={() => void open(f)}
                    className={cn(
                      "w-full border-b border-zinc-900 px-4 py-2.5 text-left text-sm transition-colors",
                      active?.path === f.path ? "bg-zinc-800" : "hover:bg-zinc-900",
                    )}
                  >
                    <div className="truncate font-mono text-xs text-zinc-300" title={f.name}>
                      {f.name}
                    </div>
                    <div className="mt-0.5 text-[11px] text-zinc-600">
                      {formatTime(f.modifiedSecs)} · {formatSize(f.size)}
                    </div>
                  </button>
                </li>
              ))}
            </ul>
          )}
        </div>

        <div className="min-w-0 flex-1 overflow-auto bg-zinc-950 p-4">
          {active ? (
            <pre className="whitespace-pre-wrap break-words font-mono text-xs leading-relaxed text-zinc-300">
              {content}
            </pre>
          ) : (
            <p className="text-sm text-zinc-600">Select a log to view its contents.</p>
          )}
        </div>
      </div>
    </div>
  );
}
