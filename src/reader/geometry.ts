import type { ReadingPosition } from "../native";

const blockSelector = "[data-reader-block]";
const headingSelector = "h1[id],h2[id],h3[id],h4[id],h5[id],h6[id]";

export type Heading = { id: string; label: string; level: number };
export type Mark = {
  x: number;
  y: number;
  width: number;
  height: number;
  active: boolean;
};
type TextPart = { node: Text; start: number; end: number };

export const unit = (value: number) => Math.min(1, Math.max(0, value || 0));

export function headings(body: HTMLElement): Heading[] {
  return Array.from(
    body.querySelectorAll<HTMLElement>(headingSelector),
    (element) => ({
      id: element.id,
      label: element.textContent?.trim() || "Section",
      level: Number(element.tagName[1]),
    }),
  );
}

export function textParts(
  root: Node,
  ignore = "[data-reader-ignore]",
): TextPart[] {
  const walker = document.createTreeWalker(
    root,
    NodeFilter.SHOW_TEXT,
    (node) => {
      const ignored = node.parentElement?.closest(ignore);
      return ignored || !node.textContent?.length
        ? NodeFilter.FILTER_REJECT
        : NodeFilter.FILTER_ACCEPT;
    },
  );
  const parts: TextPart[] = [];
  let offset = 0;
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    const end = offset + (node as Text).length;
    parts.push({ node: node as Text, start: offset, end });
    offset = end;
  }
  return parts;
}

function point(parts: TextPart[], index: number, end = false) {
  const part =
    parts.find((part) => (end ? part.end >= index : part.end > index)) ??
    parts[parts.length - 1];
  if (!part) return null;
  return {
    node: part.node,
    offset: Math.max(0, Math.min(part.node.length, index - part.start)),
  };
}

export function rangeAt(
  parts: TextPart[],
  start: number,
  end: number,
): Range | null {
  const from = point(parts, start);
  const to = point(parts, end, true);
  if (!from || !to) return null;
  const range = document.createRange();
  range.setStart(from.node, from.offset);
  range.setEnd(to.node, to.offset);
  return range;
}

function headingBefore(body: HTMLElement, y: number) {
  let previous: string | null = null;
  for (const element of body.querySelectorAll<HTMLElement>(headingSelector)) {
    if (element.getBoundingClientRect().top > y + 1) break;
    previous = element.id;
  }
  return previous;
}

function firstBlock(body: HTMLElement, viewportTop: number) {
  let block: HTMLElement | null = null;
  for (const element of body.querySelectorAll<HTMLElement>(blockSelector)) {
    const bounds = element.getBoundingClientRect();
    if (!bounds.height || bounds.bottom <= viewportTop) continue;
    if (!block) block = element;
    // Prefer the leaf block when a list item, quotation, or table wraps its text.
    else if (block.contains(element) && bounds.top <= viewportTop)
      block = element;
    else break;
  }
  return block;
}

function findAtPoint(
  body: HTMLElement,
  viewportTop: number,
  viewportBottom: number,
) {
  const rect = body.getBoundingClientRect();
  if (
    viewportTop < rect.top ||
    viewportTop >= rect.bottom ||
    viewportTop >= viewportBottom
  )
    return null;
  const range = document.caretRangeFromPoint?.(
    rect.left + Math.min(24, rect.width / 2),
    viewportTop,
  );
  if (
    range?.startContainer.nodeType !== Node.TEXT_NODE ||
    !body.contains(range.startContainer)
  )
    return null;
  const block =
    range.startContainer.parentElement?.closest<HTMLElement>(blockSelector);
  if (
    !block ||
    range.startContainer.parentElement?.closest("[data-reader-ignore]")
  )
    return null;
  const bounds = block.getBoundingClientRect();
  if (bounds.top > viewportTop || bounds.bottom < viewportTop) return null;
  const parts = textParts(block);
  const part = parts.find(({ node }) => node === range.startContainer);
  if (!part) return null;
  const character = part.start + range.startOffset;
  const text = parts.map(({ node }) => node.data).join("");
  const quote = text
    .slice(character, character + 48)
    .replace(/[\uD800-\uDFFF]/gu, "");
  return { block, character, quote: quote || null };
}

export function capturePosition(
  scroll: HTMLElement,
  body: HTMLElement,
): ReadingPosition {
  const max = scroll.scrollHeight - scroll.clientHeight;
  const progress = max > 0 ? unit(scroll.scrollTop / max) : 0;
  const bounds = scroll.getBoundingClientRect();
  const viewportTop = bounds.top + 8;
  if (scroll.scrollTop < 1) return { progress, anchor: null };
  const caret = findAtPoint(body, viewportTop, bounds.bottom);
  const block = caret?.block ?? firstBlock(body, viewportTop);
  const active = headingBefore(body, viewportTop);
  if (!block && !active) return { progress, anchor: null };
  const rect = block?.getBoundingClientRect();
  return {
    progress,
    anchor: {
      block: block?.dataset.readerBlock || null,
      heading: active,
      quote: caret?.quote ?? null,
      character: caret?.character ?? null,
      fraction: rect?.height ? unit((viewportTop - rect.top) / rect.height) : 0,
    },
  };
}

export function positionTop(
  scroll: HTMLElement,
  body: HTMLElement,
  position: ReadingPosition,
) {
  const { anchor, progress } = position;
  if (progress === 0 && !anchor) return 0;
  const viewportTop = scroll.getBoundingClientRect().top;
  if (anchor) {
    const blocks = Array.from(
      body.querySelectorAll<HTMLElement>(blockSelector),
    );
    let block = blocks.find(
      (element) => element.dataset.readerBlock === anchor.block,
    );
    if (
      anchor.quote &&
      (!block || !block.textContent?.includes(anchor.quote))
    ) {
      const matches = blocks.filter((element) =>
        element.textContent?.includes(anchor.quote ?? ""),
      );
      const leaves = matches.filter(
        (element) =>
          !matches.some(
            (other) => other !== element && element.contains(other),
          ),
      );
      if (leaves.length === 1) block = leaves[0];
      else if (block && !block.textContent?.includes(anchor.quote))
        block = undefined;
    }
    if (block) {
      const rect = block.getBoundingClientRect();
      let y = rect.top + anchor.fraction * rect.height;
      if (anchor.character !== null) {
        const parts = textParts(block);
        const length = parts[parts.length - 1]?.end ?? 0;
        const text = anchor.quote
          ? parts.map(({ node }) => node.data).join("")
          : "";
        const character =
          anchor.quote &&
          text.slice(
            anchor.character,
            anchor.character + anchor.quote.length,
          ) !== anchor.quote
            ? text.indexOf(anchor.quote)
            : anchor.character;
        if (character >= 0 && character < length) {
          const range = rangeAt(parts, character, character + 1);
          const line = range?.getClientRects()[0];
          if (line?.height) y = line.top;
        }
      }
      return scroll.scrollTop + y - viewportTop - 8;
    }
    if (anchor.heading) {
      const heading = Array.from(
        body.querySelectorAll<HTMLElement>(headingSelector),
      ).find((element) => element.id === anchor.heading);
      if (heading)
        return (
          scroll.scrollTop +
          heading.getBoundingClientRect().top -
          viewportTop -
          8
        );
    }
  }
  return progress * (scroll.scrollHeight - scroll.clientHeight);
}

export function textMatches(body: HTMLElement, query: string) {
  const term = query.trim();
  if (!term) return [];
  const pattern = new RegExp(
    term.replace(/[.*+?^$${}()|[\]\\]/g, "\\$&"),
    "giu",
  );
  const ranges: Range[] = [];
  let group: HTMLElement | null = null;
  let parts: TextPart[] = [];
  let offset = 0;
  function collect() {
    const text = parts.map(({ node }) => node.data).join("");
    for (const match of text.matchAll(pattern)) {
      const range = rangeAt(parts, match.index, match.index + match[0].length);
      if (range) ranges.push(range);
      if (ranges.length >= 1000) break;
    }
  }
  for (const { node } of textParts(body)) {
    const block =
      node.parentElement?.closest<HTMLElement>(blockSelector) ?? body;
    if (block !== group) {
      collect();
      if (ranges.length >= 1000) return ranges;
      group = block;
      parts = [];
      offset = 0;
    }
    parts.push({ node, start: offset, end: offset + node.length });
    offset += node.length;
  }
  collect();
  return ranges;
}

export function marksFor(
  ranges: Range[],
  wrap: HTMLElement,
  active: number,
): Mark[] {
  const origin = wrap.getBoundingClientRect();
  return ranges
    .flatMap((range, index) =>
      Array.from(range.getClientRects(), (rect) => ({
        x: rect.left - origin.left,
        y: rect.top - origin.top,
        width: rect.width,
        height: rect.height,
        active: index === active,
      })),
    )
    .filter((mark) => mark.width > 0 && mark.height > 0);
}
