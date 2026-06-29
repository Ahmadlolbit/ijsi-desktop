import { useEffect, useState } from "react";
import { ipc, type InstallerReport, type ToolInstallStatus } from "@/lib/ipc";
import { Button } from "@/components/ui/Button";
import { Card, CardHeader, CardTitle, CardBody } from "@/components/ui/Card";

export function SetupPage() {
  const [report, setReport] = useState<InstallerReport | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [installing, setInstalling] = useState<string | null>(null);
  const [output, setOutput] = useState<string[]>([]);

  async function load() {
    setError(null);
    try {
      setReport(await ipc.installerReport());
    } catch (e) {
      setError(String(e));
    }
  }

  useEffect(() => {
    void load();
  }, []);

  async function install(tool: ToolInstallStatus) {
    if (installing) return;
    setInstalling(tool.id);
    setOutput([`$ ${tool.commandPreview ?? `install ${tool.id}`}`]);
    const unlisten = await ipc.onInstallProgress((line) =>
      setOutput((prev) => [...prev.slice(-500), line]),
    );
    try {
      await ipc.installTool(tool.id);
      setOutput((prev) => [...prev, "Done."]);
    } catch (e) {
      setOutput((prev) => [...prev, `Failed: ${e}`]);
    } finally {
      unlisten();
      setInstalling(null);
      await load();
    }
  }

  const missing = report?.tools.filter((t) => !t.found) ?? [];

  return (
    <div className="flex h-full flex-col">
      <header className="flex items-center justify-between border-b border-zinc-800 px-8 py-5">
        <div>
          <h1 className="text-lg font-semibold">Setup</h1>
          <p className="text-sm text-zinc-500">
            Install the command-line tools ijsi needs.
          </p>
        </div>
        <Button onClick={() => void load()} disabled={installing !== null}>
          Re-check
        </Button>
      </header>

      <div className="flex-1 overflow-auto p-8">
        {error ? (
          <div className="rounded-lg border border-red-900/50 bg-red-950/30 p-4 text-sm text-red-300">
            {error}
          </div>
        ) : !report ? (
          <p className="text-sm text-zinc-500">Checking your system...</p>
        ) : (
          <div className="space-y-5">
            {!report.hasJetbrainsIde && (
              <Card className="border-amber-900/40 bg-amber-950/20">
                <CardBody className="flex items-center justify-between">
                  <div>
                    <div className="text-sm font-semibold text-amber-200">
                      No JetBrains IDE found
                    </div>
                    <div className="text-sm text-amber-200/70">
                      ijsi generates shared indexes with a JetBrains IDE. Install one via the
                      Toolbox.
                    </div>
                  </div>
                  <Button variant="primary" onClick={() => void ipc.openUrl(report.toolboxUrl)}>
                    Open JetBrains Toolbox
                  </Button>
                </CardBody>
              </Card>
            )}

            <Card>
              <CardHeader>
                <CardTitle>
                  Dependencies{" "}
                  <span className="font-normal text-zinc-500">
                    ({report.packageManagerLabel})
                  </span>
                </CardTitle>
              </CardHeader>
              <CardBody className="space-y-2">
                {report.tools.map((t) => (
                  <div
                    key={t.id}
                    className="flex items-center justify-between gap-4 border-b border-zinc-900 py-2 last:border-0"
                  >
                    <div className="min-w-0">
                      <div className="flex items-center gap-2 text-sm">
                        <span
                          className={`inline-block h-2 w-2 rounded-full ${
                            t.found ? "bg-emerald-400" : "bg-amber-400"
                          }`}
                        />
                        <span className="text-zinc-200">{t.label}</span>
                      </div>
                      <div className="truncate text-xs text-zinc-600" title={t.path ?? undefined}>
                        {t.found ? t.path : (t.commandPreview ?? "install manually")}
                      </div>
                    </div>
                    {!t.found &&
                      (t.installable ? (
                        <Button
                          onClick={() => void install(t)}
                          disabled={installing !== null}
                        >
                          {installing === t.id ? "Installing..." : "Install"}
                        </Button>
                      ) : (
                        <span className="shrink-0 text-xs text-zinc-600">manual install</span>
                      ))}
                  </div>
                ))}
                {missing.length === 0 && (
                  <p className="text-sm text-emerald-300">All dependencies are installed.</p>
                )}
              </CardBody>
            </Card>

            {output.length > 0 && (
              <Card>
                <CardHeader>
                  <CardTitle>Install output</CardTitle>
                </CardHeader>
                <CardBody>
                  <pre className="max-h-60 overflow-auto rounded-md border border-zinc-800 bg-zinc-950 p-3 font-mono text-xs text-zinc-400">
                    {output.join("\n")}
                  </pre>
                </CardBody>
              </Card>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
