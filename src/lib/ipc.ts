// Typed wrappers over the Tauri commands exposed by src-tauri (which call into ijsi-core).
// Field names mirror the Rust serde camelCase output.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  isPermissionGranted,
  requestPermission,
  sendNotification,
} from "@tauri-apps/plugin-notification";

async function notify(title: string, body: string) {
  try {
    let granted = await isPermissionGranted();
    if (!granted) {
      granted = (await requestPermission()) === "granted";
    }
    if (granted) {
      sendNotification({ title, body });
    }
  } catch {
    // notifications are best-effort
  }
}

export interface AppInfo {
  name: string;
  version: string;
  engine: string;
}

// Serde serializes the RepoStatus / Ecosystem enums in camelCase; treat them as strings and
// normalize on the UI side so small casing differences never break rendering.
export type RepoStatus = string;
export type Ecosystem = string;

export interface Repo {
  id: string;
  name: string;
  path: string;
  defaultBranch: string | null;
  headShort: string | null;
  status: RepoStatus;
  fingerprint: string | null;
  message: string | null;
  lastLogPath: string | null;
  prUrl: string | null;
  ecosystem: Ecosystem;
  selected: boolean;
}

export interface ToolStatus {
  name: string;
  command: string;
  found: boolean;
  path: string | null;
}

export interface Ide {
  home: string;
  name: string;
  version: string;
  productCode: string;
  build: string;
}

export interface IdeSelection {
  ecosystem: string;
  ide: string | null;
}

export interface Doctor {
  tools: ToolStatus[];
  ides: Ide[];
  ideSelection: IdeSelection[];
  reposDir: string;
  reposDirExists: boolean;
  repoCount: number;
  defaultBranchMode: string;
  intellijYamlVcs: string;
  minioReady: boolean;
  minioProblems: string[];
  publicBaseUrl: string | null;
  cacheDir: string;
}

export type YamlVcs = "off" | "leave" | "pr";

export interface Config {
  reposDir: string;
  cacheDir: string;
  cli: string;
  mc: string;
  composer: string;
  composerArgs: string;
  toolboxApps: string;
  ide: string;
  defaultBranch: string;
  intellijYamlVcs: YamlVcs;
  s3Alias: string;
  s3Endpoint: string;
  s3Bucket: string;
  s3Prefix: string;
  publicBaseUrl: string;
  maxJobs: number;
  indexConcurrency: number;
  reposInclude: string[];
  reposExclude: string[];
  prBranch: string;
  prTitle: string;
  prBody: string;
}

export interface RefreshSummary {
  total: number;
  indexed: number;
  upToDate: number;
  skipped: number;
  failed: number;
}

export interface ProgressEvent {
  repoId: string;
  status: RepoStatus;
  line: string | null;
  message: string | null;
  done: boolean;
  logPath: string | null;
}

export interface LogFile {
  name: string;
  path: string;
  modifiedSecs: number;
  size: number;
}

export interface Readiness {
  ready: boolean;
  problems: string[];
  client: string | null;
  target: string;
  publicBaseUrl: string | null;
  needsUpload: boolean;
}

export interface SetupReport {
  prefixWarning: boolean;
  publicBaseUrl: string | null;
}

export interface YamlDiff {
  branch: string;
  current: string | null;
  generated: string | null;
}

export interface ToolInstallStatus {
  id: string;
  label: string;
  found: boolean;
  path: string | null;
  installable: boolean;
  commandPreview: string | null;
}

export interface InstallerReport {
  packageManager: string;
  packageManagerLabel: string;
  tools: ToolInstallStatus[];
  hasJetbrainsIde: boolean;
  toolboxUrl: string;
}

export const ipc = {
  appInfo: () => invoke<AppInfo>("app_info"),
  getConfig: () => invoke<Config>("get_config"),
  setConfig: (config: Config) => invoke<void>("set_config", { config }),
  importBashConfig: () => invoke<Config>("import_bash_config"),
  scanRepos: () => invoke<Repo[]>("scan_repos"),
  runDoctor: () => invoke<Doctor>("run_doctor"),
  detectIdes: () => invoke<Ide[]>("detect_ides"),
  refresh: (force: boolean, only?: string[], noUpload?: boolean) =>
    invoke<RefreshSummary>("refresh", {
      force,
      only: only ?? null,
      onlyExact: only ? true : null,
      noUpload: noUpload ?? null,
    }),
  cancelRefresh: () => invoke<void>("cancel_refresh"),
  listLogs: () => invoke<LogFile[]>("list_logs"),
  readLog: (path: string) => invoke<string>("read_log", { path }),
  onRefreshProgress: (cb: (ev: ProgressEvent) => void) =>
    listen<ProgressEvent>("refresh:progress", (e) => cb(e.payload)),
  s3Status: () => invoke<Readiness>("s3_status"),
  s3Login: (endpoint: string, access: string, secret: string) =>
    invoke<void>("s3_login", { endpoint, access, secret }),
  s3Setup: () => invoke<SetupReport>("s3_setup"),
  s3Test: () => invoke<string>("s3_test"),
  s3Sync: () => invoke<void>("s3_sync"),
  onUploadProgress: (cb: (line: string) => void) =>
    listen<string>("upload:progress", (e) => cb(e.payload)),
  intellijYamlDiff: (repoPath: string) =>
    invoke<YamlDiff>("intellij_yaml_diff", { repoPath }),
  openUrl: (url: string) => openUrl(url),
  installerReport: () => invoke<InstallerReport>("installer_report"),
  installTool: (toolId: string) => invoke<void>("install_tool", { toolId }),
  onInstallProgress: (cb: (line: string) => void) =>
    listen<string>("install:progress", (e) => cb(e.payload)),
  resetState: () => invoke<number>("reset_state"),
  resetRepoState: (repoId: string) => invoke<void>("reset_repo_state", { repoId }),
  pruneLogs: (keep: number) => invoke<number>("prune_logs", { keep }),
  clearCache: () => invoke<void>("clear_cache"),
  notify: (title: string, body: string) => notify(title, body),
};
