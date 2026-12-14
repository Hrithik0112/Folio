import { useEffect, useState } from "react";
import {
  getArticleOrganization,
  getOrganization,
  getSeriesDetails,
} from "../native";
import type {
  ArticleOrganization,
  Organization,
  SeriesDetails,
} from "../native";

export function useCatalog(
  vaultId: string | undefined,
  articleId: string | null,
  seriesId: string | null,
  revision: string,
  onError: (error: unknown) => void,
) {
  const [overview, setOverview] = useState<{
    id: string;
    data: Organization;
  }>();
  const [article, setArticle] = useState<{
    vaultId: string;
    id: string;
    data: ArticleOrganization;
  }>();
  const [series, setSeries] = useState<{
    vaultId: string;
    id: string;
    data: SeriesDetails;
  }>();
  const selected =
    article?.id === articleId && article.vaultId === vaultId
      ? article.data
      : null;
  const chosenSeries = seriesId ?? selected?.series[0]?.seriesId ?? null;

  useEffect(() => {
    if (!vaultId) return;
    let active = true;
    void getOrganization(vaultId)
      .then((data) => {
        if (active) setOverview({ id: vaultId, data });
      })
      .catch((error) => {
        if (active) onError(error);
      });
    return () => {
      active = false;
    };
  }, [vaultId, revision, onError]);

  useEffect(() => {
    if (!vaultId || !articleId) return;
    let active = true;
    void getArticleOrganization(vaultId, articleId)
      .then((data) => {
        if (active) setArticle({ vaultId, id: articleId, data });
      })
      .catch((error) => {
        if (active) onError(error);
      });
    return () => {
      active = false;
    };
  }, [vaultId, articleId, revision, onError]);

  useEffect(() => {
    if (!vaultId || !chosenSeries) return;
    let active = true;
    void getSeriesDetails(vaultId, chosenSeries)
      .then((data) => {
        if (active) setSeries({ vaultId, id: chosenSeries, data });
      })
      .catch((error) => {
        if (active) onError(error);
      });
    return () => {
      active = false;
    };
  }, [vaultId, chosenSeries, revision, onError]);

  return {
    overview: overview?.id === vaultId ? (overview?.data ?? null) : null,
    article: selected,
    series:
      series?.id === chosenSeries && series.vaultId === vaultId
        ? series.data
        : null,
  };
}
