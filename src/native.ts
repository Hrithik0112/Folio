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
