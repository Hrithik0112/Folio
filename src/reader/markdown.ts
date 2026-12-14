import type { Element, ElementContent, Root } from "hast";

const blocks = new Set([
  "p",
  "li",
  "pre",
  "blockquote",
  "table",
  "td",
  "th",
  "img",
  "hr",
]);
const heading = /^h[1-6]$/;

export function headingSlug(text: string) {
  return (
    text
      .normalize("NFKC")
      .trim()
      .toLowerCase()
      .replace(/[^\p{L}\p{N}\p{M}_\-\s]/gu, "")
      .replace(/\s+/g, "-")
      .replace(/^-+|-+$/g, "")
      .slice(0, 120) || "section"
  );
}

function textOf(nodes: ElementContent[]): string {
  return nodes
    .map((node) => {
      if (node.type === "text") return node.value;
      if (node.type !== "element") return "";
      return node.tagName === "img"
        ? String(node.properties.alt ?? "")
        : textOf(node.children);
    })
    .join("");
}

export function readerStructure() {
  return (root: Root) => {
    const ids = new Set<string>();
    let blockIndex = 0;
    function visit(element: Element) {
      if (heading.test(element.tagName)) {
        const slug = headingSlug(textOf(element.children));
        let id = slug;
        let suffix = 1;
        while (ids.has(id)) id = `${slug}-${suffix++}`;
        ids.add(id);
        element.properties.id = id;
      }
      if (blocks.has(element.tagName) || heading.test(element.tagName)) {
        const source = element.position?.start.offset ?? "unknown";
        element.properties["data-reader-block"] =
          `${element.tagName}-${source}-${blockIndex++}`;
      }
      for (const child of element.children) {
        if (child.type === "element") visit(child);
      }
    }
    for (const child of root.children) {
      if (child.type === "element") visit(child);
    }
  };
}

export function safeLink(value: string): string {
  if (value.startsWith("#")) return value;
  try {
    const url = new URL(value);
    return (url.protocol === "https:" || url.protocol === "http:") &&
      !url.username &&
      !url.password
      ? url.href
      : "";
  } catch {
    return "";
  }
}

export function imageReference(value: string) {
  try {
    return decodeURIComponent(value);
  } catch {
    return value;
  }
}
