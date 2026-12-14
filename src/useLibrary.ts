import { useEffect, useRef, useState } from "react";
import { listArticles } from "./native";
import type {
  LibraryFilter,
  LibraryPage,
  LibrarySort,
  LibraryView,
} from "./native";

type Result = { scope: string; version: string; page: LibraryPage };

export function useLibrary(
  vaultId: string | undefined,
  view: LibraryView,
  sort: LibrarySort,
  revision: string,
  filter: LibraryFilter,
  onError: (failure: unknown) => void,
) {
  const [result, setResult] = useState<Result>();
  const [loadingNext, setLoadingNext] = useState(false);
  const scopeKey = JSON.stringify([vaultId, view, sort, filter]);
  const key = JSON.stringify([scopeKey, revision]);
  const currentKey = useRef(key);
  const pendingNext = useRef<string | null>(null);
  const page = result?.scope === scopeKey ? result.page : null;
  useEffect(() => {
    currentKey.current = key;
    pendingNext.current = null;
    setLoadingNext(false);
    if (!vaultId) return;
    let stopped = false;
    void listArticles(vaultId, view, sort, null, filter)
      .then((page) => {
        if (!stopped) setResult({ scope: scopeKey, version: key, page });
      })
      .catch((failure) => {
        if (!stopped) onError(failure);
      });
    return () => {
      stopped = true;
    };
  }, [vaultId, view, sort, key, scopeKey, filter, onError]);

  async function nextPage() {
    if (
      !vaultId ||
      !page?.next ||
      result?.version !== key ||
      pendingNext.current === key
    )
      return;
    pendingNext.current = key;
    setLoadingNext(true);
    try {
      const next = await listArticles(vaultId, view, sort, page.next, filter);
      if (currentKey.current !== key) return;
      setResult({
        scope: scopeKey,
        version: key,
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
