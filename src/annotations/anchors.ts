import type { AnnotationAnchor } from "../native";
import { rangeAt, textParts } from "../reader/geometry";

const contextSize = 64;
const headingSelector = "h1[id],h2[id],h3[id],h4[id],h5[id],h6[id]";
const exclude = "[data-reader-ignore], [data-annotation-ignore]";
type Span = { start: number; end: number };

export function locatePassage(
  text: string,
  sourceHash: string,
  anchor: AnnotationAnchor,
  headingAt: (offset: number) => string | null,
): Span | null {
  const { quote, prefix, suffix, start, end, heading } = anchor;
  if (!quote) return null;
  if (
    sourceHash === anchor.sourceHash &&
    text.slice(start, end) === quote &&
    text.slice(Math.max(0, start - prefix.length), start) === prefix &&
    text.slice(end, end + suffix.length) === suffix &&
    headingAt(start) === heading
  ) {
    return { start, end };
  }

  let winner: Span | null = null;
  let best = -1;
  let candidates = 0;
  for (
    let at = text.indexOf(quote);
    at >= 0;
    at = text.indexOf(quote, at + 1)
  ) {
    if (++candidates > 2_000) return null;
    const after = at + quote.length;
    let beforeMatch = 0;
    while (
      beforeMatch < prefix.length &&
      at > beforeMatch &&
      text[at - 1 - beforeMatch] === prefix[prefix.length - 1 - beforeMatch]
    )
      beforeMatch++;
    let afterMatch = 0;
    while (
      afterMatch < suffix.length &&
      text[after + afterMatch] === suffix[afterMatch]
    )
      afterMatch++;

    // Proximity to the old offset cannot disambiguate repeated passages.
    const context = beforeMatch + afterMatch;
    const evidence =
      context >= 12 ||
      (context >= 4 &&
        beforeMatch === prefix.length &&
        afterMatch === suffix.length);
    const score = evidence
      ? context * 2 + Number(heading !== null && headingAt(at) === heading)
      : 0;
    if (score > best) {
      best = score;
      winner = { start: at, end: after };
    } else if (score === best) {
      winner = null;
    }
  }
  return best > 0 || (candidates === 1 && !anchor.repeated) ? winner : null;
}

export function articleText(body: HTMLElement) {
  const parts = textParts(body, exclude);
  const raw = parts.map(({ node }) => node.data).join("");
  const starts = new Uint32Array(raw.length);
  const ends = new Uint32Array(raw.length);
  const chunks: string[] = [];
  let length = 0;
  for (const match of raw.matchAll(/\s+|\S+/g)) {
    const value = match[0];
    if (/^\s/.test(value)) {
      if (length && match.index + value.length < raw.length) {
        starts[length] = match.index;
        ends[length++] = match.index + value.length;
        chunks.push(" ");
      }
    } else {
      for (let index = 0; index < value.length; index++) {
        starts[length] = match.index + index;
        ends[length++] = match.index + index + 1;
      }
      chunks.push(value);
    }
  }
  const text = chunks.join("");
  const headings = Array.from(
    body.querySelectorAll<HTMLElement>(headingSelector),
  );

  function toRange({ start, end }: Span) {
    const first = starts[start];
    const last = ends[end - 1];
    return first !== undefined &&
      last !== undefined &&
      end > start &&
      end <= length
      ? rangeAt(parts, first, last)
      : null;
  }

  function headingAt(index: number) {
    const rawStart = starts[index] ?? 0;
    const leaf = parts.find(({ end }) => end > rawStart)?.node;
    if (!leaf) return null;
    let previous: string | null = null;
    for (const heading of headings) {
      if (
        !heading.contains(leaf) &&
        !(
          heading.compareDocumentPosition(leaf) &
          Node.DOCUMENT_POSITION_FOLLOWING
        )
      )
        break;
      previous = heading.id;
    }
    return previous;
  }

  function rawOffset(container: Node, offset: number) {
    const caret = document.createRange();
    caret.setStart(container, offset);
    caret.collapse(true);
    let result = 0;
    for (const part of parts) {
      if (part.node === container) return part.start + offset;
      if (caret.comparePoint(part.node, part.node.length) > 0) break;
      result = part.end;
    }
    return result;
  }

  function selected(range: Range, sourceHash: string): AnnotationAnchor | null {
    if (
      range.collapsed ||
      !body.contains(range.startContainer) ||
      !body.contains(range.endContainer) ||
      [range.startContainer, range.endContainer].some((node) =>
        (node instanceof Element ? node : node.parentElement)?.closest(exclude),
      )
    )
      return null;
    const from = rawOffset(range.startContainer, range.startOffset);
    const to = rawOffset(range.endContainer, range.endOffset);
    let start = boundary(ends, from + 1);
    let end = boundary(starts, to);
    if (text[start] === " ") start++;
    if (text[end - 1] === " ") end--;
    const quote = text.slice(start, end);
    if (end <= start || quote.length > 2_000 || /[\uD800-\uDFFF]/u.test(quote))
      return null;
    return {
      quote,
      prefix: text
        .slice(Math.max(0, start - contextSize), start)
        .replace(/[\uD800-\uDFFF]/gu, ""),
      suffix: text
        .slice(end, end + contextSize)
        .replace(/[\uD800-\uDFFF]/gu, ""),
      start,
      end,
      heading: headingAt(start),
      sourceHash,
      repeated:
        text.indexOf(quote) !== start || text.indexOf(quote, start + 1) >= 0,
    };
  }

  function boundary(offsets: Uint32Array, threshold: number) {
    let begin = 0;
    let end = length;
    while (begin < end) {
      const middle = Math.floor((begin + end) / 2);
      if ((offsets[middle] ?? length) < threshold) begin = middle + 1;
      else end = middle;
    }
    return begin;
  }

  return { text, headingAt, toRange, selected };
}
