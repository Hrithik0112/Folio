import { invoke, isTauri } from "@tauri-apps/api/core";

export type Vault = { id: string; name: string; available: boolean };
export type Job = {
  id: string;
  status: "queued" | "running" | "completed" | "cancelled" | "failed";
  filesFound: number;
  unreadableEntries: number;
};
export type VaultSelection = { vault: Vault; job: Job | null };

export const desktop = isTauri();
export const restoreVault = () =>
  desktop
    ? invoke<VaultSelection | null>("restore_vault")
    : Promise.resolve(null);
export const chooseVault = (mode: "open" | "create" | "relink") =>
  invoke<VaultSelection | null>("choose_vault", { mode });
export const getJob = (id: string) => invoke<Job | null>("get_job", { id });
export const cancelJob = (id: string) =>
  invoke<Job | null>("cancel_job", { id });

export function errorMessage(error: unknown) {
  if (
    error &&
    typeof error === "object" &&
    "message" in error &&
    typeof error.message === "string"
  ) {
    return error.message;
  }
  return "Folio could not finish that action. Try again.";
}

export function jobActive(job: Job | null | undefined) {
  return job?.status === "queued" || job?.status === "running";
}

export type LibraryView =
  "all" | "inbox" | "reading" | "completed" | "favorites";
export type LibrarySort = "imported" | "modified" | "title" | "lastOpened";
type Cursor = { key: string; row: number };
export type Article = {
  id: string;
  title: string;
  author: string | null;
  minutes: number;
  status: "unread" | "reading" | "completed";
  favorite: boolean;
  thumbnail: string | null;
  sourceUrl: string | null;
};
export type LibraryPage = {
  articles: Article[];
  next: Cursor | null;
  counts: [number, number, number, number, number];
};
export type DuplicatePolicy = "skip" | "keep" | "update";
export type ImportReport = {
  id: string;
  vaultId: string;
  status: "running" | "completed" | "cancelled";
  queued: number;
  importing: string | null;
  completed: number;
  skipped: number;
  failed: number;
  retryable: number;
  items: {
    name: string;
    outcome: "imported" | "skipped" | "failed";
    detail: string;
  }[];
};

export const listArticles = (
  vaultId: string,
  view: LibraryView,
  sort: LibrarySort,
  cursor: Cursor | null,
) => invoke<LibraryPage>("list_articles", { vaultId, view, sort, cursor });
export const chooseImport = (folder: boolean, policy: DuplicatePolicy) =>
  invoke<ImportReport | null>("choose_import", { folder, policy });
export const importStatus = () => invoke<ImportReport | null>("import_status");
export const cancelImport = (id: string) =>
  invoke<void>("cancel_import", { id });
export const retryImport = (id: string) =>
  invoke<ImportReport>("retry_import", { id });
