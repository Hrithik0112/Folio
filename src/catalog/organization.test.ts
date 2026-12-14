import { describe, expect, it } from "vitest";
import type { SeriesPart } from "../native";
import { seriesNavigation, topicRows } from "./organization";

describe("organization navigation", () => {
  it("places topics below their parent regardless of the original row order", () => {
    expect(
      topicRows([
        { id: "child", name: "Storage", count: 1, parentId: "parent" },
        { id: "parent", name: "Systems", count: 2, parentId: null },
        { id: "other", name: "Databases", count: 1, parentId: null },
      ]).map(({ topic, depth }) => [topic.id, depth]),
    ).toEqual([
      ["parent", 0],
      ["child", 1],
      ["other", 0],
    ]);
  });

  it("uses numeric series order and skips read articles when finding the next unread part", () => {
    const parts: SeriesPart[] = [
      {
        articleId: "part-7",
        title: "Part 7",
        part: 7,
        supplemental: false,
        status: "completed",
        duplicate: false,
      },
      {
        articleId: "part-9",
        title: "Part 9",
        part: 9,
        supplemental: false,
        status: "reading",
        duplicate: false,
      },
      {
        articleId: "part-10",
        title: "Part 10",
        part: 10,
        supplemental: false,
        status: "unread",
        duplicate: false,
      },
    ];
    const navigation = seriesNavigation(parts, "part-9");
    expect(navigation.previous?.part).toBe(7);
    expect(navigation.next?.part).toBe(10);
    expect(navigation.unread?.part).toBe(10);
    expect(seriesNavigation(parts, "part-10").unread).toBeUndefined();
  });
});
