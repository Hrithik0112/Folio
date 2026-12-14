import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { ReaderArticle } from "../native";
import ReaderMarkdown from "./ReaderMarkdown";
import { highlight } from "./highlight";
import { headingSlug, safeLink } from "./markdown";
import { columnWidth, readerPreferences } from "./preferences";

describe("reader", () => {
  it("renders GFM, gives repeated headings different IDs, and keeps remote images offline", () => {
    const article: ReaderArticle = {
      session: "session",
      title: "Guide",
      author: null,
      minutes: 1,
      sourceUrl: null,
      markdown: [
        "# Guide",
        "",
        "## Diagram",
        "",
        "## Diagram",
        "",
        "- [x] Check",
        "",
        "| Name | Value |",
        "| --- | --- |",
        "| One | Two |",
        "",
        "```js",
        "const value = 3;",
        "```",
        "",
        "<iframe src='https://example.invalid'></iframe>",
        "",
        "![Remote](https://example.invalid/remote.png)",
        "",
        "[Top](#guide)",
      ].join("\n"),
      sourceHash: "fixture",
      assets: [],
      reading: { status: "unread", progress: 0, anchor: null },
    };
    const markup = renderToStaticMarkup(
      <ReaderMarkdown
        article={article}
        onError={() => {}}
        onHeading={() => {}}
        onImage={() => {}}
      />,
    );
    expect(markup).toContain('id="diagram"');
    expect(markup).toContain('id="diagram-1"');
    expect(markup).toContain("data-reader-block");
    expect(markup).toContain("<table>");
    expect(markup).toContain('type="checkbox"');
    expect(markup).toContain("const value = 3;");
    expect(markup).toContain("Image unavailable");
    expect(markup).toContain('href="#guide"');
    expect(markup).not.toContain("https://example.invalid");
  });

  it("validates persisted preferences and allows explicit web links and internal anchors", () => {
    expect(
      readerPreferences({
        size: 60,
        lineHeight: 0,
        font: "other",
        theme: "dark",
      }),
    ).toMatchObject({
      size: 30,
      lineHeight: 1.2,
      font: "Georgia",
      theme: "dark",
    });
    expect(
      columnWidth(readerPreferences({ width: "custom", customWidth: 60 })),
    ).toBe(60);
    expect(headingSlug(" Part 2: Storage & Costs ")).toBe(
      "part-2-storage-costs",
    );
    expect(safeLink("https://example.test/path")).toBe(
      "https://example.test/path",
    );
    expect(safeLink("file:///example")).toBe("");
    expect(safeLink("#part-2")).toBe("#part-2");
  });

  it("lazily generates light and dark tokens for supported languages", async () => {
    const tokens = await highlight("const price = 3;", "js");
    expect(
      tokens
        ?.flat()
        .map((token) => token.content)
        .join(""),
    ).toBe("const price = 3;");
    expect(
      tokens
        ?.flat()
        .some(
          (token) => token.light && token.dark && token.light !== token.dark,
        ),
    ).toBe(true);
    expect(await highlight("unknown", "nonexistent")).toBeNull();
  });
});
