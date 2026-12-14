import { invoke, isTauri } from "@tauri-apps/api/core";

export type Vault = { id: string; name: string; available: boolean };
export type Job = {
  id: string;
  status: "queued" | "running" | "completed" | "cancelled" | "failed";
  filesFound: number;
  rebuilding?: boolean;
  unreadableEntries: number;
};
export type VaultSelection = {
  vault: Vault;
  job: Job | null;
  watching?: boolean;
};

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
export type LibrarySort =
  | "imported"
  | "modified"
  | "title"
  | "lastOpened"
  | "seriesPosition"
  | "collectionOrder";
export type LibraryScope = {
  kind: "topic" | "collection" | "series";
  id: string;
};
export type LibraryFilter = {
  scope: LibraryScope | null;
  tagId: string | null;
};
export type ArticleStatus = "unread" | "reading" | "completed";
type Cursor = { key: string; row: number };
export type Article = {
  id: string;
  title: string;
  author: string | null;
  minutes: number;
  status: ArticleStatus;
  favorite: boolean;
  thumbnail: string | null;
  sourceUrl: string | null;
  seriesPart?: number | null;
  supplemental?: boolean;
  duplicatePart?: boolean;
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
  filter: LibraryFilter,
) =>
  invoke<LibraryPage>("list_articles", { vaultId, view, sort, cursor, filter });
export const chooseImport = (folder: boolean, policy: DuplicatePolicy) =>
  invoke<ImportReport | null>("choose_import", { folder, policy });
export const importStatus = () => invoke<ImportReport | null>("import_status");
export const cancelImport = (id: string) =>
  invoke<void>("cancel_import", { id });
export const retryImport = (id: string) =>
  invoke<ImportReport>("retry_import", { id });

export type ReadingAnchor = {
  block: string | null;
  heading: string | null;
  quote: string | null;
  character: number | null;
  fraction: number;
};
export type ReadingPosition = {
  progress: number;
  anchor: ReadingAnchor | null;
};
export type ReadingState = ReadingPosition & { status: Article["status"] };
type ReadingUpdate = ReadingPosition & {
  started: boolean;
  completed?: boolean;
};
export type ReaderArticle = {
  session: string;
  title: string;
  author: string | null;
  minutes: number;
  sourceUrl: string | null;
  markdown: string;
  sourceHash: string;
  assets: { reference: string; index: number }[];
  reading: ReadingState;
};

export const getReaderArticle = (
  vaultId: string,
  articleId: string,
  knownSourceHash: string | null,
) =>
  invoke<ReaderArticle | null>("get_reader_article", {
    vaultId,
    articleId,
    knownSourceHash,
  });
export const getReaderImage = (session: string, index: number) =>
  invoke<ArrayBuffer>("get_reader_image", { session, index });
export const saveReaderPosition = (session: string, update: ReadingUpdate) =>
  invoke<ReadingState>("save_reader_position", { session, update });
export const openReaderLink = (url: string) =>
  desktop ? invoke<void>("open_reader_link", { url }) : Promise.resolve();
export const copyReaderCode = (text: string) =>
  desktop
    ? invoke<void>("copy_reader_code", { text })
    : navigator.clipboard.writeText(text);

export type SearchHit = {
  id: string;
  title: string;
  author: string | null;
  snippet: { text: string; hit: boolean }[];
};
export type SearchPage = { hits: SearchHit[]; next: number | null };
export type Group = "tag" | "collection" | "series";
export type Named = { id: string; name: string; count: number };
export type Topic = Named & { parentId: string | null };
export type SeriesSuggestion = {
  articleId: string;
  title: string;
  suggestion: { name: string; part: number };
};
export type Organization = {
  topics: Topic[];
  tags: Named[];
  collections: Named[];
  series: Named[];
  suggestions: SeriesSuggestion[];
};
export type SeriesMembership = {
  seriesId: string;
  name: string;
  part: number;
  supplemental: boolean;
};
export type ArticleOrganization = {
  topicId: string | null;
  tagIds: string[];
  collectionIds: string[];
  series: SeriesMembership[];
  favorite: boolean;
  status: ArticleStatus;
  suggestion: SeriesSuggestion["suggestion"] | null;
};
export type SeriesPart = {
  articleId: string;
  title: string;
  part: number;
  supplemental: boolean;
  status: ArticleStatus;
  duplicate: boolean;
};
export type SeriesDetails = {
  name: string;
  parts: SeriesPart[];
  gaps: { start: number; end: number }[];
  gapCount: number;
  completed: number;
};
export type OrganizationChange =
  | {
      type: "saveTopic";
      id: string | null;
      name: string;
      parentId: string | null;
    }
  | { type: "saveGroup"; group: Group; id: string | null; name: string }
  | { type: "removeTag"; id: string }
  | { type: "mergeTags"; from: string; into: string }
  | { type: "assignTopic"; articleId: string; topicId: string | null }
  | { type: "assignTag"; articleId: string; tagId: string; included: boolean }
  | {
      type: "assignCollection";
      articleId: string;
      collectionId: string;
      included: boolean;
    }
  | {
      type: "moveCollection";
      articleId: string;
      collectionId: string;
      direction: "up" | "down";
    }
  | {
      type: "assignSeries";
      articleId: string;
      seriesId: string;
      part: number | null;
      supplemental: boolean;
    }
  | { type: "confirmSuggestion"; articleId: string }
  | { type: "setStatus"; articleId: string; status: ArticleStatus }
  | { type: "toggleFavorite"; articleId: string };

export const searchArticles = (
  vaultId: string,
  query: string,
  offset: number | null,
) => invoke<SearchPage>("search_articles", { vaultId, query, offset });
export const getOrganization = (vaultId: string) =>
  invoke<Organization>("organization_overview", { vaultId });
export const getArticleOrganization = (vaultId: string, articleId: string) =>
  invoke<ArticleOrganization>("article_organization", { vaultId, articleId });
export const getSeriesDetails = (vaultId: string, seriesId: string) =>
  invoke<SeriesDetails>("series_details", { vaultId, seriesId });
export const changeOrganization = (
  vaultId: string,
  change: OrganizationChange,
) => invoke<string | null>("change_organization", { vaultId, change });
export const revealArticle = (vaultId: string, articleId: string) =>
  invoke<void>("reveal_article", { vaultId, articleId });

export type BackupSummary = {
  vaultName: string;
  articles: number;
  organizers: number;
};
export type BackupPreview = {
  token: string;
  summary: BackupSummary;
  matched: number;
  unmatched: number;
  withExistingMetadata: number;
};
export type RestorePolicy = "keepExisting" | "restoreSaved";

export const createBackup = (vaultId: string) =>
  invoke<BackupSummary | null>("create_backup", { vaultId });
export const previewRestore = (vaultId: string) =>
  invoke<BackupPreview | null>("preview_restore", { vaultId });
export const restoreBackup = (
  vaultId: string,
  token: string,
  policy: RestorePolicy,
) => invoke<number>("restore_backup", { vaultId, token, policy });
export const discardRestore = (token: string) =>
  invoke<void>("discard_restore", { token });
export const rebuildIndex = (vaultId: string) =>
  invoke<Job>("rebuild_index", { vaultId });

export const annotationColors = ["yellow", "green", "blue", "pink"] as const;
export type AnnotationColor = (typeof annotationColors)[number];
export type AnnotationAnchor = {
  quote: string;
  prefix: string;
  suffix: string;
  start: number;
  end: number;
  heading: string | null;
  sourceHash: string;
  repeated: boolean;
};
export type Annotation = {
  id: string;
  articleId: string;
  title: string;
  available: boolean;
  sourceUrl: string | null;
  anchor: AnnotationAnchor;
  color: AnnotationColor;
  note: string;
  createdAt: string;
  updatedAt: string;
};
export type AnnotationChange =
  | {
      type: "create";
      articleId: string;
      anchor: AnnotationAnchor;
      color: AnnotationColor;
      note: string;
    }
  | { type: "update"; id: string; color: AnnotationColor; note: string }
  | { type: "delete"; id: string };

export const listAnnotations = (
  vaultId: string,
  articleId: string | null,
  query = "",
  offset = 0,
) =>
  invoke<{ items: Annotation[]; next: number | null }>("list_annotations", {
    vaultId,
    articleId,
    query,
    offset,
  });

export const changeAnnotation = (vaultId: string, update: AnnotationChange) =>
  invoke<void>("change_annotation", { vaultId, update });

export const exportAnnotations = (
  vaultId: string,
  articleId: string | null,
  query: string,
) => invoke<number | null>("export_annotations", { vaultId, articleId, query });
