import { useEffect, useState } from "react";
import { ipc, type Config, type Readiness } from "@/lib/ipc";
import { Button } from "@/components/ui/Button";
import { Card, CardHeader, CardTitle, CardBody } from "@/components/ui/Card";

export function MinioPage() {
  const [config, setConfig] = useState<Config | null>(null);
  const [readiness, setReadiness] = useState<Readiness | null>(null);
  const [access, setAccess] = useState("");
  const [secret, setSecret] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [testOutput, setTestOutput] = useState<string | null>(null);
  const [syncLog, setSyncLog] = useState<string[]>([]);

  async function loadAll() {
    setError(null);
    try {
      const [c, r] = await Promise.all([ipc.getConfig(), ipc.s3Status()]);
      setConfig(c);
      setReadiness(r);
    } catch (e) {
      setError(String(e));
    }
  }

  useEffect(() => {
    void loadAll();
  }, []);

  function field<K extends keyof Config>(key: K, value: Config[K]) {
    setConfig((c) => (c ? { ...c, [key]: value } : c));
  }

  async function withBusy(label: string, fn: () => Promise<void>) {
    setBusy(label);
    setError(null);
    setNote(null);
    try {
      await fn();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  }

  const saveSettings = () =>
    withBusy("save", async () => {
      if (config) await ipc.setConfig(config);
      setNote("Settings saved.");
      setReadiness(await ipc.s3Status());
    });

  const login = () =>
    withBusy("login", async () => {
      if (!config) return;
      await ipc.s3Login(config.s3Endpoint, access, secret);
      setSecret("");
      setNote("Credentials stored in the MinIO client.");
      setReadiness(await ipc.s3Status());
    });

  const test = () =>
    withBusy("test", async () => {
      setTestOutput(await ipc.s3Test());
    });

  const setup = () =>
    withBusy("setup", async () => {
      const report = await ipc.s3Setup();
      setNote(
        report.prefixWarning
          ? "Bucket ready and public. Warning: no prefix set, the whole bucket is public/listable."
          : `Bucket ready and public at ${report.publicBaseUrl ?? "the configured URL"}.`,
      );
      setReadiness(await ipc.s3Status());
    });

  const sync = () =>
    withBusy("sync", async () => {
      setSyncLog([]);
      const unlisten = await ipc.onUploadProgress((line) =>
        setSyncLog((prev) => [...prev.slice(-400), line]),
      );
      try {
        await ipc.s3Sync();
        setNote("Upload complete.");
      } finally {
        unlisten();
        setReadiness(await ipc.s3Status());
      }
    });

  return (
    <div className="flex h-full flex-col">
      <header className="flex items-center justify-between border-b border-zinc-800 px-8 py-5">
        <div>
          <h1 className="text-lg font-semibold">MinIO</h1>
          <p className="text-sm text-zinc-500">Where prebuilt indexes are hosted for your team.</p>
        </div>
        <Button onClick={() => void loadAll()}>Refresh status</Button>
      </header>

      <div className="flex-1 overflow-auto p-8">
        {error && (
          <div className="mb-4 rounded-lg border border-red-900/50 bg-red-950/30 p-4 text-sm text-red-300">
            {error}
          </div>
        )}
        {note && (
          <div className="mb-4 rounded-lg border border-emerald-900/50 bg-emerald-950/30 p-4 text-sm text-emerald-300">
            {note}
          </div>
        )}

        <div className="grid grid-cols-1 gap-5 lg:grid-cols-2">
          <Card>
            <CardHeader>
              <CardTitle>Readiness</CardTitle>
            </CardHeader>
            <CardBody className="space-y-2 text-sm">
              {!readiness ? (
                <p className="text-zinc-500">Checking...</p>
              ) : (
                <>
                  <div className="flex items-center gap-2">
                    <span
                      className={`inline-block h-2.5 w-2.5 rounded-full ${
                        readiness.ready ? "bg-emerald-400" : "bg-amber-400"
                      }`}
                    />
                    <span
                      className={readiness.ready ? "text-emerald-300" : "text-amber-300"}
                    >
                      {readiness.ready ? "Ready to upload" : "Not ready"}
                    </span>
                  </div>
                  <Line label="Client" value={readiness.client ?? "not found"} />
                  <Line label="Target" value={readiness.target} />
                  <Line label="Public URL" value={readiness.publicBaseUrl ?? "unset"} />
                  {readiness.needsUpload && (
                    <Line label="Pending" value="indexes awaiting upload" />
                  )}
                  {readiness.problems.length > 0 && (
                    <ul className="mt-1 list-disc space-y-1 pl-5 text-zinc-400">
                      {readiness.problems.map((p) => (
                        <li key={p}>{p}</li>
                      ))}
                    </ul>
                  )}
                </>
              )}
            </CardBody>
          </Card>

          <Card>
            <CardHeader>
              <CardTitle>Credentials</CardTitle>
            </CardHeader>
            <CardBody className="space-y-3">
              <Input
                label="Endpoint"
                value={config?.s3Endpoint ?? ""}
                onChange={(v) => field("s3Endpoint", v)}
                placeholder="https://minio.example.com:9000"
              />
              <Input label="Access key" value={access} onChange={setAccess} />
              <Input label="Secret key" value={secret} onChange={setSecret} type="password" />
              <Button variant="primary" onClick={() => void login()} disabled={busy !== null}>
                {busy === "login" ? "Saving..." : "Save credentials"}
              </Button>
            </CardBody>
          </Card>

          <Card>
            <CardHeader>
              <CardTitle>Bucket</CardTitle>
            </CardHeader>
            <CardBody className="space-y-3">
              <Input
                label="Bucket"
                value={config?.s3Bucket ?? ""}
                onChange={(v) => field("s3Bucket", v)}
              />
              <Input
                label="Prefix"
                value={config?.s3Prefix ?? ""}
                onChange={(v) => field("s3Prefix", v)}
                placeholder="optional"
              />
              <Input
                label="Public base URL"
                value={config?.publicBaseUrl ?? ""}
                onChange={(v) => field("publicBaseUrl", v)}
                placeholder="blank = derive from endpoint"
              />
              <div className="flex gap-2">
                <Button onClick={() => void saveSettings()} disabled={busy !== null}>
                  {busy === "save" ? "Saving..." : "Save"}
                </Button>
                <Button onClick={() => void setup()} disabled={busy !== null}>
                  {busy === "setup" ? "Setting up..." : "Create bucket + make public"}
                </Button>
              </div>
            </CardBody>
          </Card>

          <Card>
            <CardHeader>
              <CardTitle>Actions</CardTitle>
            </CardHeader>
            <CardBody className="space-y-3">
              <div className="flex gap-2">
                <Button onClick={() => void test()} disabled={busy !== null}>
                  {busy === "test" ? "Testing..." : "Test connection"}
                </Button>
                <Button variant="primary" onClick={() => void sync()} disabled={busy !== null}>
                  {busy === "sync" ? "Uploading..." : "Re-upload now"}
                </Button>
              </div>
              {testOutput !== null && (
                <pre className="max-h-40 overflow-auto rounded-md border border-zinc-800 bg-zinc-950 p-3 font-mono text-xs text-zinc-400">
                  {testOutput || "(no output)"}
                </pre>
              )}
              {syncLog.length > 0 && (
                <pre className="max-h-40 overflow-auto rounded-md border border-zinc-800 bg-zinc-950 p-3 font-mono text-xs text-zinc-400">
                  {syncLog.join("\n")}
                </pre>
              )}
            </CardBody>
          </Card>
        </div>
      </div>
    </div>
  );
}

function Line({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex justify-between gap-4">
      <span className="text-zinc-500">{label}</span>
      <span className="break-all text-right text-zinc-300">{value}</span>
    </div>
  );
}

function Input({
  label,
  value,
  onChange,
  placeholder,
  type = "text",
}: {
  label: string;
  value: string;
  onChange: (v: string) => void;
  placeholder?: string;
  type?: string;
}) {
  return (
    <label className="block">
      <span className="mb-1 block text-xs text-zinc-500">{label}</span>
      <input
        type={type}
        value={value}
        placeholder={placeholder}
        onChange={(e) => onChange(e.currentTarget.value)}
        className="w-full rounded-md border border-zinc-800 bg-zinc-950 px-3 py-1.5 text-sm text-zinc-200 placeholder:text-zinc-600 focus:border-zinc-600 focus:outline-none"
      />
    </label>
  );
}
