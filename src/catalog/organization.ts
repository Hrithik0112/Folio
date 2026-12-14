import type { SeriesPart, Topic } from "../native";

export function topicRows(topics: Topic[]) {
  const children = new Map<string | null, Topic[]>();
  for (const topic of topics) {
    const siblings = children.get(topic.parentId) ?? [];
    siblings.push(topic);
    children.set(topic.parentId, siblings);
  }
  const rows: { topic: Topic; depth: number }[] = [];
  const pending = (children.get(null) ?? [])
    .slice()
    .reverse()
    .map((topic) => ({ topic, depth: 0 }));
  while (pending.length) {
    const item = pending.pop();
    if (!item) break;
    rows.push(item);
    const nested = children.get(item.topic.id) ?? [];
    for (let index = nested.length - 1; index >= 0; index--) {
      const topic = nested[index];
      if (topic) pending.push({ topic, depth: item.depth + 1 });
    }
  }
  return rows;
}

export function seriesNavigation(parts: SeriesPart[], current: string | null) {
  const index = parts.findIndex((part) => part.articleId === current);
  const previous = index > 0 ? parts[index - 1] : undefined;
  const next = index >= 0 ? parts[index + 1] : undefined;
  const unread =
    parts.slice(index + 1).find((part) => part.status === "unread") ??
    (index > 0
      ? parts.slice(0, index).find((part) => part.status === "unread")
      : undefined);
  return { previous, next, unread };
}
