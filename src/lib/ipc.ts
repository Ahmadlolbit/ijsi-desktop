// Typed wrappers over the Tauri commands exposed by src-tauri (which call into ijsi-core).
// Field names mirror the Rust serde camelCase output.
import { invoke } from "@tauri-apps/api/core";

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

export interface Doctor {
  tools: ToolStatus[];
  ides: Ide[];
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
  toolboxApps: string;
  ide: string;
  defaultBranch: string;
  intellijYamlVcs: YamlVcs;
  s3Alias: string;
  s3Endpoint: string;
  s3Bucket: string;
  s3Prefix: string;
  publicBaseUrl: string;
}

export const ipc = {
  appInfo: () => invoke<AppInfo>("app_info"),
  getConfig: () => invoke<Config>("get_config"),
  setConfig: (config: Config) => invoke<void>("set_config", { config }),
  scanRepos: () => invoke<Repo[]>("scan_repos"),
  runDoctor: () => invoke<Doctor>("run_doctor"),
  detectIdes: () => invoke<Ide[]>("detect_ides"),
};
