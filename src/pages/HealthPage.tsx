import { useEffect, useState, type ReactNode } from "react";
import { ipc, type Doctor } from "@/lib/ipc";
import { Button } from "@/components/ui/Button";
import { Card, CardHeader, CardTitle, CardBody } from "@/components/ui/Card";

export function HealthPage() {
  const [doctor, setDoctor] = useState<Doctor | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);

  async function load() {
    setLoading(true);
    setError(null);
    try {
      setDoctor(await ipc.runDoctor());
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    void load();
  }, []);

  return (
    <div className="flex h-full flex-col">
      <header className="flex items-center justify-between border-b border-zinc-800 px-8 py-5">
        <div>
          <h1 className="text-lg font-semibold">Health</h1>
          <p className="text-sm text-zinc-500">Tools, IDEs, and MinIO readiness.</p>
        </div>
        <Button onClick={() => void load()} disabled={loading}>
          {loading ? "Checking..." : "Re-check"}
        </Button>
      </header>

      <div className="flex-1 overflow-auto p-8">
        {error ? (
          <div className="rounded-lg border border-red-900/50 bg-red-950/30 p-4 text-sm text-red-300">
            {error}
          </div>
        ) : !doctor ? (
          <p className="text-sm text-zinc-500">Running health check...</p>
        ) : (
          <div className="grid grid-cols-1 gap-5 lg:grid-cols-2">
            <Card>
              <CardHeader>
                <CardTitle>Tools</CardTitle>
              </CardHeader>
              <CardBody className="space-y-2">
                {doctor.tools.map((t) => (
                  <div key={t.name} className="flex items-center justify-between text-sm">
                    <span className="text-zinc-300">{t.name}</span>
                    <span className={t.found ? "text-emerald-300" : "text-red-300"}>
                      {t.found ? (t.path ?? t.command) : `not found (${t.command})`}
                    </span>
                  </div>
                ))}
              </CardBody>
            </Card>

            <Card>
              <CardHeader>
                <CardTitle>JetBrains IDEs</CardTitle>
              </CardHeader>
              <CardBody className="space-y-2">
                {doctor.ides.length === 0 ? (
                  <p className="text-sm text-zinc-500">
                    None detected. Install one via the JetBrains Toolbox.
                  </p>
                ) : (
                  doctor.ides.map((ide) => (
                    <div key={ide.home} className="flex items-center justify-between text-sm">
                      <span className="text-zinc-300">
                        {ide.name} {ide.version}
                      </span>
                      <span className="font-mono text-xs text-zinc-500">{ide.productCode}</span>
                    </div>
                  ))
                )}
                {doctor.ideSelection.length > 0 && (
                  <div className="border-t border-zinc-800 pt-2">
                    <div className="mb-1 text-xs uppercase tracking-wide text-zinc-500">
                      Selected for indexing
                    </div>
                    {doctor.ideSelection.map((s) => (
                      <div key={s.ecosystem} className="flex justify-between gap-3 text-sm">
                        <span className="text-zinc-400">{s.ecosystem}</span>
                        <span className={s.ide ? "text-right text-zinc-300" : "text-red-300"}>
                          {s.ide ?? "none usable"}
                        </span>
                      </div>
                    ))}
                  </div>
                )}
              </CardBody>
            </Card>

            <Card>
              <CardHeader>
                <CardTitle>Repositories</CardTitle>
              </CardHeader>
              <CardBody className="space-y-1 text-sm text-zinc-300">
                <Row label="Folder">
                  {doctor.reposDir}{" "}
                  <span className={doctor.reposDirExists ? "text-emerald-300" : "text-red-300"}>
                    ({doctor.reposDirExists ? "found" : "missing"})
                  </span>
                </Row>
                <Row label="Discovered">{doctor.repoCount}</Row>
                <Row label="Branch">{doctor.defaultBranchMode}</Row>
                <Row label="intellij.yaml">{doctor.intellijYamlVcs}</Row>
                <Row label="Cache">{doctor.cacheDir}</Row>
              </CardBody>
            </Card>

            <Card>
              <CardHeader>
                <CardTitle>MinIO readiness</CardTitle>
              </CardHeader>
              <CardBody className="space-y-2 text-sm">
                <div className="flex items-center gap-2">
                  <span
                    className={`inline-block h-2 w-2 rounded-full ${
                      doctor.minioReady ? "bg-emerald-400" : "bg-amber-400"
                    }`}
                  />
                  <span className={doctor.minioReady ? "text-emerald-300" : "text-amber-300"}>
                    {doctor.minioReady ? "Ready" : "Not ready"}
                  </span>
                </div>
                <Row label="Public URL">{doctor.publicBaseUrl ?? "unset"}</Row>
                {doctor.minioProblems.length > 0 && (
                  <ul className="mt-1 list-disc space-y-1 pl-5 text-zinc-400">
                    {doctor.minioProblems.map((p) => (
                      <li key={p}>{p}</li>
                    ))}
                  </ul>
                )}
              </CardBody>
            </Card>
          </div>
        )}
      </div>
    </div>
  );
}

function Row({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex justify-between gap-4">
      <span className="text-zinc-500">{label}</span>
      <span className="text-right text-zinc-300">{children}</span>
    </div>
  );
}
