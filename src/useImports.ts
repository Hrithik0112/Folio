import { useCallback, useEffect, useRef, useState } from "react";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import {
  cancelImport,
  chooseImport,
  desktop,
  importStatus,
  retryImport,
} from "./native";
import type { DuplicatePolicy, ImportReport } from "./native";

export function useImports(
  vaultId: string | undefined,
  onError: (failure: unknown) => void,
) {
  const [current, setCurrent] = useState<ImportReport | null>(null);
  const [choosing, setChoosing] = useState(false);
  const [policy, setPolicy] = useState<DuplicatePolicy>("skip");
  const picker = useRef(false);
  const report = current?.vaultId === vaultId ? current : null;
  const activeId = report?.status === "running" ? report.id : null;

  const start = useCallback(
    async (folder: boolean) => {
      if (!desktop || !vaultId || picker.current || activeId) return;
      picker.current = true;
      setChoosing(true);
      try {
        const next = await chooseImport(folder, policy);
        if (next) setCurrent(next);
      } catch (failure) {
        onError(failure);
      } finally {
        picker.current = false;
        setChoosing(false);
      }
    },
    [vaultId, activeId, policy, onError],
  );

  useEffect(() => {
    if (!desktop) return;
    const window = getCurrentWebviewWindow();
    const dropped = window.listen<ImportReport | string>(
      "import:dropped",
      ({ payload }) => {
        if (typeof payload === "string") onError({ message: payload });
        else setCurrent(payload);
      },
    );
    const menu = window.listen("menu:import-files", () => void start(false));
    void dropped.catch(onError);
    void menu.catch(onError);
    return () => {
      void dropped.then((dispose) => dispose()).catch(console.error);
      void menu.then((dispose) => dispose()).catch(console.error);
    };
  }, [onError, start]);

  useEffect(() => {
    if (!desktop || !vaultId) return;
    let stopped = false;
    void importStatus()
      .then((report) => {
        if (!stopped && report?.vaultId === vaultId)
          setCurrent((current) => current ?? report);
      })
      .catch(onError);
    return () => {
      stopped = true;
    };
  }, [vaultId, onError]);

  useEffect(() => {
    if (!activeId) return;
    let stopped = false;
    let handle: number | undefined;
    async function poll() {
      try {
        const next = await importStatus();
        if (stopped || next?.id !== activeId) return;
        setCurrent((current) => (current?.id === activeId ? next : current));
        if (next.status === "running") handle = window.setTimeout(poll, 250);
      } catch (failure) {
        if (!stopped) onError(failure);
      }
    }
    handle = window.setTimeout(poll, 250);
    return () => {
      stopped = true;
      window.clearTimeout(handle);
    };
  }, [activeId, onError]);

  async function dismissOrCancel() {
    if (!report) return;
    if (report.status !== "running") {
      setCurrent(null);
      return;
    }
    try {
      await cancelImport(report.id);
    } catch (failure) {
      onError(failure);
    }
  }
  async function retry() {
    if (!report?.retryable || picker.current) return;
    picker.current = true;
    setChoosing(true);
    try {
      setCurrent(await retryImport(report.id));
    } catch (failure) {
      onError(failure);
    } finally {
      picker.current = false;
      setChoosing(false);
    }
  }
  return { report, choosing, policy, setPolicy, start, dismissOrCancel, retry };
}
