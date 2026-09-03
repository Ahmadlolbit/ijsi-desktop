import { useEffect, useMemo, useState } from "react";
import { ipc, type Repo, type RefreshSummary } from "@/lib/ipc";
import { StatusChip } from "@/components/StatusChip";
import { Button } from "@/components/ui/Button";
import { DiffModal } from "@/components/DiffModal";
import { MessageWithLinks } from "@/components/MessageWithLinks";

const ECOSYSTEM_LABELS: Record<string, string> = {
  php: "PHP",
  javascript: "JavaScript",
  python: "Python",
  go: "Go",
  jvm: "JVM",
  ruby: "Ruby",
  rust: "Rust",
  unknown: "—",
};

function ecoLabel(e: string): string {
  return ECOSYSTEM_LABELS[e.toLowerCase()] ?? e;
}

export function RepositoriesPage() {
  const [repos, setRepos] = useState<Repo[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const [summary, setSummary] = useState<RefreshSummary | null>(null);
  const [filter, setFilter] = useState("");
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [diffRepo, setDiffRepo] = useState<Repo | null>(null);
  const [skipUpload, setSkipUpload] = useState(false);

  async function load() {
    setLoading(true);
    setError(null);
    try {
      setRepos(await ipc.scanRepos());
      setSelected(new Set());
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    void load();
  }, []);

  const filtered = useMemo(() => {
    const f = filter.trim().toLowerCase();
    const list = repos ?? [];
    return f ? list.filter((r) => r.name.toLowerCase().includes(f)) : list;
  }, [repos, filter]);

  async function startRefresh(force: boolean, only?: string[]) {
    if (refreshing) return;
    setRefreshing(true);
    setSummary(null);
    setError(null);
    const unlisten = await ipc.onRefreshProgress((ev) => {
      setRepos((prev) =>
        prev
          ? prev.map((r) =>
              r.id === ev.repoId
                ? { ...r, status: ev.status, message: ev.line ?? ev.message ?? r.message }
                : r,
            )
          : prev,
      );
    });
    try {
      const s = await ipc.refresh(force, only, skipUpload);
      setSummary(s);
      void ipc.notify(
        s.failed > 0 ? "ijsi refresh finished with failures" : "ijsi refresh complete",
        `indexed ${s.indexed} · up to date ${s.upToDate} · skipped ${s.skipped} · failed ${s.failed}`,
      );
    } catch (e) {
      setError(String(e));
    } finally {
      unlisten();
      setRefreshing(false);
      await load();
    }
  }

  function toggle(id: string) {
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(id)) {
        next.delete(id);
      } else {
        next.add(id);
      }
      return next;
    });
  }

  function toggleAll() {
    setSelected((prev) =>
      prev.size === filtered.length && filtered.length > 0
        ? new Set()
        : new Set(filtered.map((r) => r.id)),
    );
  }

  const selectedNames = (repos ?? []).filter((r) => selected.has(r.id)).map((r) => r.name);

  async function forgetRepo(r: Repo) {
    try {
      await ipc.resetRepoState(r.id);
      await load();
    } catch (e) {
      setError(String(e));
    }
  }

  return (
    <div className="flex h-full flex-col">
      <header className="flex items-center justify-between border-b border-zinc-800 px-8 py-5">
        <div>
          <h1 className="text-lg font-semibold">Repositories</h1>
          <p className="text-sm text-zinc-500">
            Manage JetBrains shared indexes across your repository fleet.
          </p>
        </div>
        <div className="flex items-center gap-2">
          <Button onClick={() => void load()} disabled={loading || refreshing}>
            {loading ? "Scanning..." : "Rescan"}
          </Button>
          <Button onClick={() => void startRefresh(false)} disabled={refreshing}>
            {refreshing ? "Refreshing..." : "Refresh"}
          </Button>
          <Button variant="primary" onClick={() => void startRefresh(true)} disabled={refreshing}>
            Force re-index
          </Button>
          {refreshing && (
            <Button onClick={() => void ipc.cancelRefresh()}>Cancel</Button>
          )}
          <label className="flex items-center gap-1.5 text-xs text-zinc-400">
            <input
              type="checkbox"
              checked={skipUpload}
              onChange={(e) => setSkipUpload(e.currentTarget.checked)}
            />
            Skip upload
          </label>
        </div>
      </header>

      {summary && (
        <div className="border-b border-zinc-800 bg-zinc-900/40 px-8 py-2 text-sm text-zinc-300">
          Last run: indexed {summary.indexed} · up to date {summary.upToDate} · skipped{" "}
          {summary.skipped} · failed {summary.failed} (of {summary.total})
        </div>
      )}

      <div className="flex items-center gap-3 border-b border-zinc-800 px-8 py-3">
        <input
          value={filter}
          onChange={(e) => setFilter(e.currentTarget.value)}
          placeholder="Filter repositories..."
          className="w-64 rounded-md border border-zinc-800 bg-zinc-950 px-3 py-1.5 text-sm text-zinc-200 placeholder:text-zinc-600 focus:border-zinc-600 focus:outline-none"
        />
        <span className="text-xs text-zinc-500">
          {(repos?.length ?? 0)} repos{selected.size > 0 ? ` - ${selected.size} selected` : ""}
        </span>
        <div className="ml-auto flex items-center gap-2">
          <Button
            disabled={selected.size === 0 || refreshing}
            onClick={() => void startRefresh(false, selectedNames)}
          >
            Index selected
          </Button>
        </div>
      </div>

      <div className="flex-1 overflow-auto px-8 py-4">
        {error ? (
          <div className="rounded-lg border border-red-900/50 bg-red-950/30 p-4 text-sm text-red-300">
            {error}
          </div>
        ) : loading && !repos ? (
          <p className="text-sm text-zinc-500">Scanning repositories...</p>
        ) : filtered.length === 0 ? (
          <div className="rounded-lg border border-zinc-800 bg-zinc-900/40 p-8 text-center">
            <p className="text-sm text-zinc-400">
              {repos && repos.length === 0
                ? "No repositories found. Set your repos folder in Settings."
                : "No repositories match the filter."}
            </p>
          </div>
        ) : (
          <table className="w-full border-separate border-spacing-y-1 text-sm">
            <thead>
              <tr className="text-left text-xs uppercase tracking-wide text-zinc-500">
                <th className="px-3 py-2">
                  <input
                    type="checkbox"
                    checked={selected.size === filtered.length && filtered.length > 0}
                    onChange={toggleAll}
                    aria-label="Select all"
                  />
                </th>
                <th className="px-3 py-2">Repository</th>
                <th className="px-3 py-2">Branch</th>
                <th className="px-3 py-2">Type</th>
                <th className="px-3 py-2">Status</th>
                <th className="px-3 py-2 text-right">Actions</th>
              </tr>
            </thead>
            <tbody>
              {filtered.map((r) => (
                <tr key={r.id} className="bg-zinc-900/40">
                  <td className="rounded-l-md px-3 py-2.5">
                    <input
                      type="checkbox"
                      checked={selected.has(r.id)}
                      onChange={() => toggle(r.id)}
                      aria-label={`Select ${r.name}`}
                    />
                  </td>
                  <td className="px-3 py-2.5">
                    <div className="flex items-center gap-2">
                      <span className="font-medium text-zinc-100">{r.name}</span>
                      <button
                        onClick={() => setDiffRepo(r)}
                        className="text-xs text-zinc-500 hover:text-zinc-300"
                        title="Preview the intellij.yaml diff"
                      >
                        diff
                      </button>
                    </div>
                    {r.message && (
                      <MessageWithLinks
                        text={r.message}
                        className="block text-xs text-zinc-500"
                      />
                    )}
                  </td>
                  <td className="px-3 py-2.5 font-mono text-xs text-zinc-400">
                    {r.defaultBranch ?? "-"}
                    {r.headShort ? `@${r.headShort}` : ""}
                  </td>
                  <td className="px-3 py-2.5 text-zinc-400">{ecoLabel(r.ecosystem)}</td>
                  <td className="px-3 py-2.5">
                    <StatusChip status={r.status} />
                  </td>
                  <td className="rounded-r-md px-3 py-2.5">
                    <div className="flex justify-end gap-2 text-xs">
                      <button
                        disabled={refreshing}
                        onClick={() => void startRefresh(false, [r.name])}
                        className="text-zinc-500 hover:text-zinc-300 disabled:opacity-40"
                        title="Index this repo now"
                      >
                        index
                      </button>
                      <button
                        disabled={refreshing}
                        onClick={() => void startRefresh(true, [r.name])}
                        className="text-zinc-500 hover:text-zinc-300 disabled:opacity-40"
                        title="Force re-index this repo"
                      >
                        force
                      </button>
                      <button
                        disabled={refreshing}
                        onClick={() => void forgetRepo(r)}
                        className="text-zinc-500 hover:text-zinc-300 disabled:opacity-40"
                        title="Forget the stored fingerprint"
                      >
                        forget
                      </button>
                    </div>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>

      {diffRepo && (
        <DiffModal
          name={diffRepo.name}
          path={diffRepo.path}
          onClose={() => setDiffRepo(null)}
        />
      )}
    </div>
  );
}
