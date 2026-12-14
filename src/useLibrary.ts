import { useEffect, useRef, useState } from "react";
import { listArticles } from "./native";
import type { LibraryPage, LibrarySort, LibraryView } from "./native";

type Result = { key: string; page: LibraryPage };

export function useLibrary(
  vaultId: string | undefined,
  view: LibraryView,
  sort: LibrarySort,
  revision: string,
  onError: (failure: unknown) => void,
) {
  const [result, setResult] = useState<Result>();
  const [loadingNext, setLoadingNext] = useState(false);
  const key = JSON.stringify([vaultId, view, sort, revision]);
  const currentKey = useRef(key);
  const pendingNext = useRef<string | null>(null);
  const page = result?.key === key ? result.page : null;
  useEffect(() => {
    currentKey.current = key;
    pendingNext.current = null;
    setLoadingNext(false);
    if (!vaultId) return;
    let stopped = false;
    void listArticles(vaultId, view, sort, null)
      .then((page) => {
        if (!stopped) setResult({ key, page });
      })
      .catch((failure) => {
        if (!stopped) onError(failure);
      });
    return () => {
      stopped = true;
    };
  }, [vaultId, view, sort, key, onError]);

  async function nextPage() {
    if (!vaultId || !page?.next || pendingNext.current === key) return;
    pendingNext.current = key;
    setLoadingNext(true);
    try {
      const next = await listArticles(vaultId, view, sort, page.next);
      if (currentKey.current !== key) return;
      setResult({
        key,
        page: { ...next, articles: [...page.articles, ...next.articles] },
      });
    } catch (failure) {
      if (currentKey.current === key) onError(failure);
    } finally {
      if (pendingNext.current === key) {
        pendingNext.current = null;
        setLoadingNext(false);
      }
    }
  }
  return { page, loadingNext, nextPage };
}
