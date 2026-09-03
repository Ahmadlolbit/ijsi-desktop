import { useEffect, useState } from "react";
import { ipc, type Config, type YamlVcs } from "@/lib/ipc";
import { Button } from "@/components/ui/Button";
import { cn } from "@/lib/utils";

type StringField = Exclude<
  keyof Config,
  | "intellijYamlVcs"
  | "maxJobs"
  | "indexConcurrency"
  | "reposInclude"
  | "reposExclude"
  | "prBody"
>;

const LIST_FIELDS: { key: "reposInclude" | "reposExclude"; label: string; hint: string }[] = [
  {
    key: "reposInclude",
    label: "Only these repos",
    hint: "comma-separated names, * wildcards; empty = all discovered repos",
  },
  {
    key: "reposExclude",
    label: "Never these repos",
    hint: "comma-separated names, * wildcards; applied after the include list",
  },
];

const NUMBER_FIELDS: { key: "maxJobs" | "indexConcurrency"; label: string; hint: string }[] = [
  { key: "maxJobs", label: "Worker threads", hint: "0 = auto (cpus - 2)" },
  {
    key: "indexConcurrency",
    label: "Concurrent index runs",
    hint: "1 = serial (safe default); raise only if the indexer tolerates parallel runs",
  },
];

const FIELDS: { key: StringField; label: string; hint?: string }[] = [
  { key: "reposDir", label: "Repositories folder" },
  { key: "ide", label: "IDE", hint: "auto, or an absolute IDE install path" },
  { key: "defaultBranch", label: "Default branch", hint: "blank = auto-detect" },
  { key: "cli", label: "Indexer CLI" },
  { key: "composer", label: "Composer command" },
  {
    key: "composerArgs",
    label: "Extra composer flags",
    hint: "appended to composer install, e.g. --ignore-platform-reqs",
  },
  { key: "mc", label: "MinIO client", hint: "mc or mcli" },
  { key: "cacheDir", label: "Cache folder" },
  { key: "toolboxApps", label: "Toolbox apps folder" },
  { key: "s3Alias", label: "S3 alias" },
  { key: "s3Endpoint", label: "S3 endpoint", hint: "https://..." },
  { key: "s3Bucket", label: "S3 bucket" },
  { key: "s3Prefix", label: "S3 prefix", hint: "optional" },
  { key: "publicBaseUrl", label: "Public base URL", hint: "blank = derive from endpoint" },
];

const PR_FIELDS: { key: "prBranch" | "prTitle"; label: string; hint: string }[] = [
  { key: "prBranch", label: "PR branch", hint: "blank = ijsi/intellij-yaml" },
  { key: "prTitle", label: "PR title", hint: "also the commit message; blank = intellij.yaml fix" },
];

const VCS_OPTIONS: { value: YamlVcs; label: string }[] = [
  { value: "pr", label: "Pull request" },
  { value: "leave", label: "Write only" },
  { value: "off", label: "Off" },
];

export function SettingsPage() {
  const [config, setConfig] = useState<Config | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [saved, setSaved] = useState(false);

  useEffect(() => {
    ipc.getConfig().then(setConfig).catch((e) => setError(String(e)));
  }, []);

  function update(key: StringField, value: string) {
    setConfig((c) => (c ? { ...c, [key]: value } : c));
    setSaved(false);
  }

  async function save() {
    if (!config) return;
    setSaving(true);
    setError(null);
    try {
      await ipc.setConfig(config);
      setSaved(true);
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  }

  const [maintNote, setMaintNote] = useState<string | null>(null);
  const [maintBusy, setMaintBusy] = useState(false);
  const [listText, setListText] = useState<Record<string, string>>({});

  async function runMaint(fn: () => Promise<string>) {
    setMaintBusy(true);
    setMaintNote(null);
    try {
      setMaintNote(await fn());
    } catch (e) {
      setMaintNote(`Error: ${e}`);
    } finally {
      setMaintBusy(false);
    }
  }

  return (
    <div className="flex h-full flex-col">
      <header className="flex items-center justify-between border-b border-zinc-800 px-8 py-5">
        <div>
          <h1 className="text-lg font-semibold">Settings</h1>
          <p className="text-sm text-zinc-500">Configuration shared with the bash tool's keys.</p>
        </div>
        <div className="flex items-center gap-3">
          {saved && <span className="text-xs text-emerald-400">Saved</span>}
          <Button variant="primary" onClick={() => void save()} disabled={!config || saving}>
            {saving ? "Saving..." : "Save"}
          </Button>
        </div>
      </header>

      <div className="flex-1 overflow-auto p-8">
        {error && (
          <div className="mb-4 rounded-lg border border-red-900/50 bg-red-950/30 p-4 text-sm text-red-300">
            {error}
          </div>
        )}
        {!config ? (
          <p className="text-sm text-zinc-500">Loading configuration...</p>
        ) : (
          <div className="max-w-2xl space-y-5">
            {FIELDS.map((f) => (
              <div key={f.key} className="grid grid-cols-[200px_1fr] items-center gap-4">
                <label className="text-sm text-zinc-400" htmlFor={f.key}>
                  {f.label}
                  {f.hint && <span className="block text-xs text-zinc-600">{f.hint}</span>}
                </label>
                <input
                  id={f.key}
                  value={config[f.key]}
                  onChange={(e) => update(f.key, e.currentTarget.value)}
                  className="rounded-md border border-zinc-800 bg-zinc-950 px-3 py-1.5 text-sm text-zinc-200 focus:border-zinc-600 focus:outline-none"
                />
              </div>
            ))}

            <div className="grid grid-cols-[200px_1fr] items-center gap-4">
              <span className="text-sm text-zinc-400">
                intellij.yaml
                <span className="block text-xs text-zinc-600">how it reaches version control</span>
              </span>
              <div className="flex gap-1">
                {VCS_OPTIONS.map((o) => (
                  <button
                    key={o.value}
                    onClick={() => setConfig((c) => (c ? { ...c, intellijYamlVcs: o.value } : c))}
                    className={cn(
                      "rounded-md px-3 py-1.5 text-sm transition-colors",
                      config.intellijYamlVcs === o.value
                        ? "bg-emerald-600 text-white"
                        : "bg-zinc-800 text-zinc-300 hover:bg-zinc-700",
                    )}
                  >
                    {o.label}
                  </button>
                ))}
              </div>
            </div>

            <div className="border-t border-zinc-800 pt-5">
              <div className="mb-2 text-sm font-medium text-zinc-300">intellij.yaml pull request</div>
              {PR_FIELDS.map((f) => (
                <div key={f.key} className="grid grid-cols-[200px_1fr] items-center gap-4 pb-3">
                  <label className="text-sm text-zinc-400" htmlFor={f.key}>
                    {f.label}
                    <span className="block text-xs text-zinc-600">{f.hint}</span>
                  </label>
                  <input
                    id={f.key}
                    value={config[f.key]}
                    onChange={(e) => update(f.key, e.currentTarget.value)}
                    className="rounded-md border border-zinc-800 bg-zinc-950 px-3 py-1.5 text-sm text-zinc-200 focus:border-zinc-600 focus:outline-none"
                  />
                </div>
              ))}
              <div className="grid grid-cols-[200px_1fr] items-start gap-4 pb-3">
                <label className="pt-1.5 text-sm text-zinc-400" htmlFor="prBody">
                  PR body
                  <span className="block text-xs text-zinc-600">
                    {"{branch}"} expands to the PR branch
                  </span>
                </label>
                <textarea
                  id="prBody"
                  rows={4}
                  value={config.prBody}
                  onChange={(e) => {
                    const value = e.currentTarget.value;
                    setConfig((c) => (c ? { ...c, prBody: value } : c));
                    setSaved(false);
                  }}
                  className="rounded-md border border-zinc-800 bg-zinc-950 px-3 py-1.5 text-sm text-zinc-200 focus:border-zinc-600 focus:outline-none"
                />
              </div>
            </div>

            <div className="border-t border-zinc-800 pt-5">
              <div className="mb-2 text-sm font-medium text-zinc-300">Fleet filter</div>
              {LIST_FIELDS.map((f) => (
                <div key={f.key} className="grid grid-cols-[200px_1fr] items-center gap-4 pb-3">
                  <label className="text-sm text-zinc-400" htmlFor={f.key}>
                    {f.label}
                    <span className="block text-xs text-zinc-600">{f.hint}</span>
                  </label>
                  <input
                    id={f.key}
                    value={listText[f.key] ?? config[f.key].join(", ")}
                    onChange={(e) => {
                      const raw = e.currentTarget.value;
                      setListText((t) => ({ ...t, [f.key]: raw }));
                      const list = raw
                        .split(",")
                        .map((v) => v.trim())
                        .filter((v) => v.length > 0);
                      setConfig((c) => (c ? { ...c, [f.key]: list } : c));
                      setSaved(false);
                    }}
                    className="rounded-md border border-zinc-800 bg-zinc-950 px-3 py-1.5 text-sm text-zinc-200 focus:border-zinc-600 focus:outline-none"
                  />
                </div>
              ))}
            </div>

            <div className="border-t border-zinc-800 pt-5">
              <div className="mb-2 text-sm font-medium text-zinc-300">Performance</div>
              {NUMBER_FIELDS.map((f) => (
                <div key={f.key} className="grid grid-cols-[200px_1fr] items-center gap-4 pb-3">
                  <label className="text-sm text-zinc-400" htmlFor={f.key}>
                    {f.label}
                    <span className="block text-xs text-zinc-600">{f.hint}</span>
                  </label>
                  <input
                    id={f.key}
                    type="number"
                    min={0}
                    value={config[f.key]}
                    onChange={(e) => {
                      const value = Math.max(0, Number(e.currentTarget.value) || 0);
                      setConfig((c) => (c ? { ...c, [f.key]: value } : c));
                      setSaved(false);
                    }}
                    className="w-32 rounded-md border border-zinc-800 bg-zinc-950 px-3 py-1.5 text-sm text-zinc-200 focus:border-zinc-600 focus:outline-none"
                  />
                </div>
              ))}
            </div>

            <div className="border-t border-zinc-800 pt-5">
              <div className="mb-2 text-sm font-medium text-zinc-300">Import</div>
              <div className="flex flex-wrap items-center gap-2">
                <Button
                  disabled={maintBusy}
                  onClick={() =>
                    void runMaint(async () => {
                      const imported = await ipc.importBashConfig();
                      setConfig(imported);
                      setSaved(true);
                      return "Imported the bash tool's config.";
                    })
                  }
                >
                  Import bash tool config
                </Button>
                <span className="text-xs text-zinc-600">
                  Reads ~/.config/ijsi/config and overlays it onto these settings.
                </span>
              </div>
            </div>

            <div className="border-t border-zinc-800 pt-5">
              <div className="mb-2 text-sm font-medium text-zinc-300">Maintenance</div>
              <div className="flex flex-wrap gap-2">
                <Button
                  disabled={maintBusy}
                  onClick={() =>
                    void runMaint(
                      async () => `Forgot ${await ipc.resetState()} repo state file(s).`,
                    )
                  }
                >
                  Forget all index state
                </Button>
                <Button
                  disabled={maintBusy}
                  onClick={() =>
                    void runMaint(async () => `Pruned ${await ipc.pruneLogs(100)} old log(s).`)
                  }
                >
                  Prune logs (keep 100)
                </Button>
                <Button
                  disabled={maintBusy}
                  onClick={() =>
                    void runMaint(async () => {
                      await ipc.clearCache();
                      return "Cache cleared.";
                    })
                  }
                >
                  Clear cache
                </Button>
              </div>
              {maintNote && <div className="mt-2 text-xs text-zinc-400">{maintNote}</div>}
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
