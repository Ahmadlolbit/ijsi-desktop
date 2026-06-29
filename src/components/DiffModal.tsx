import { useEffect, useState } from "react";
import { ipc, type YamlDiff } from "@/lib/ipc";
import { Button } from "@/components/ui/Button";
import { cn } from "@/lib/utils";

export function DiffModal({
  name,
  path,
  onClose,
}: {
  name: string;
  path: string;
  onClose: () => void;
}) {
  const [diff, setDiff] = useState<YamlDiff | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    ipc
      .intellijYamlDiff(path)
      .then(setDiff)
      .catch((e) => setError(String(e)));
  }, [path]);

  const currentLines = (diff?.current ?? "").split("\n");
  const generatedLines = (diff?.generated ?? "").split("\n");
  const currentSet = new Set(currentLines);
  const generatedSet = new Set(generatedLines);

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-8"
      onClick={onClose}
    >
      <div
        className="flex h-full max-h-[80vh] w-full max-w-5xl flex-col rounded-xl border border-zinc-800 bg-zinc-950"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-zinc-800 px-5 py-3">
          <div>
            <div className="text-sm font-semibold">{name} — intellij.yaml diff</div>
            <div className="text-xs text-zinc-500">
              {diff ? `origin/${diff.branch} vs generated` : "loading..."}
            </div>
          </div>
          <Button onClick={onClose}>Close</Button>
        </div>
        <div className="min-h-0 flex-1 overflow-auto p-4">
          {error ? (
            <p className="text-sm text-red-300">{error}</p>
          ) : !diff ? (
            <p className="text-sm text-zinc-500">Loading diff...</p>
          ) : !diff.current && !diff.generated ? (
            <p className="text-sm text-zinc-500">
              No intellij.yaml on origin or in the working tree yet.
            </p>
          ) : (
            <div className="grid grid-cols-2 gap-4">
              <Pane
                title={`origin/${diff.branch}`}
                lines={currentLines}
                otherSet={generatedSet}
                kind="removed"
                empty={!diff.current}
              />
              <Pane
                title="generated"
                lines={generatedLines}
                otherSet={currentSet}
                kind="added"
                empty={!diff.generated}
              />
            </div>
          )}
        </div>
      </div>
    </div>
  );
}

function Pane({
  title,
  lines,
  otherSet,
  kind,
  empty,
}: {
  title: string;
  lines: string[];
  otherSet: Set<string>;
  kind: "added" | "removed";
  empty: boolean;
}) {
  return (
    <div className="rounded-md border border-zinc-800">
      <div className="border-b border-zinc-800 px-3 py-1.5 text-xs font-medium text-zinc-400">
        {title}
      </div>
      <pre className="overflow-auto p-3 font-mono text-xs leading-relaxed text-zinc-300">
        {empty ? (
          <span className="text-zinc-600">(absent)</span>
        ) : (
          lines.map((l, i) => (
            <div
              key={i}
              className={cn(
                !otherSet.has(l) &&
                  (kind === "added"
                    ? "bg-emerald-500/10 text-emerald-300"
                    : "bg-red-500/10 text-red-300"),
              )}
            >
              {l || " "}
            </div>
          ))
        )}
      </pre>
    </div>
  );
}
