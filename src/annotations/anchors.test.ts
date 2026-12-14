import { describe, expect, it } from "vitest";
import type { AnnotationAnchor } from "../native";
import { locatePassage } from "./anchors";

const anchor: AnnotationAnchor = {
  quote: "selected passage",
  prefix: "An identifiable introduction. ",
  suffix: " followed by an identifiable ending.",
  start: 32,
  end: 48,
  heading: null,
  sourceHash: "old",
  repeated: false,
};
const headingAt = () => null;

describe("highlight anchoring", () => {
  const passage = anchor.prefix + anchor.quote + anchor.suffix;

  it("re-anchors after edits move an intact passage", () => {
    const text = "An inserted paragraph. " + passage;
    const start = text.indexOf(anchor.quote);
    expect(locatePassage(text, "new", anchor, headingAt)).toEqual({
      start,
      end: start + anchor.quote.length,
    });
  });

  it("uses contextual evidence to distinguish repeated quotes after edits", () => {
    const text = "Elsewhere: selected passage. " + passage;
    const start = text.lastIndexOf(anchor.quote);
    expect(locatePassage(text, "new", anchor, headingAt)?.start).toBe(start);
  });

  it("leaves identical duplicated passages unresolved after a change", () => {
    expect(
      locatePassage(passage + passage, "new", anchor, headingAt),
    ).toBeNull();
  });

  it("resolves an unchanged duplicate using the stored offset and exact context", () => {
    const text = passage + passage;
    const start = text.lastIndexOf(anchor.quote);
    expect(
      locatePassage(
        text,
        "old",
        {
          ...anchor,
          repeated: true,
          start,
          end: start + anchor.quote.length,
        },
        headingAt,
      )?.start,
    ).toBe(start);
  });

  it("avoids attaching a deleted duplicate to the surviving unrelated passage", () => {
    expect(
      locatePassage(
        "Elsewhere: selected passage.",
        "new",
        { ...anchor, repeated: true },
        headingAt,
      ),
    ).toBeNull();
    expect(
      locatePassage("Selected text removed.", "new", anchor, headingAt),
    ).toBeNull();
  });
});
