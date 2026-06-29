import { useEffect, useState } from "react";
import { ipc } from "@/lib/ipc";
import { Sidebar, type PageKey } from "@/components/Sidebar";
import { RepositoriesPage } from "@/pages/RepositoriesPage";
import { MinioPage } from "@/pages/MinioPage";
import { LogsPage } from "@/pages/LogsPage";
import { HealthPage } from "@/pages/HealthPage";
import { SetupPage } from "@/pages/SetupPage";
import { SettingsPage } from "@/pages/SettingsPage";

function App() {
  const [page, setPage] = useState<PageKey>("repos");
  const [engine, setEngine] = useState<string | null>(null);

  useEffect(() => {
    ipc
      .appInfo()
      .then((info) => setEngine(info.engine))
      .catch(() => setEngine(null));
  }, []);

  return (
    <div className="flex h-full w-full bg-zinc-950 text-zinc-100">
      <Sidebar active={page} onNavigate={setPage} engine={engine} />
      <main className="flex flex-1 flex-col overflow-hidden">
        {page === "repos" && <RepositoriesPage />}
        {page === "minio" && <MinioPage />}
        {page === "logs" && <LogsPage />}
        {page === "health" && <HealthPage />}
        {page === "setup" && <SetupPage />}
        {page === "settings" && <SettingsPage />}
      </main>
    </div>
  );
}

export default App;
