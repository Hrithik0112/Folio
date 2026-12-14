import { ChevronLeft, ChevronRight } from "lucide-react";
import type { SeriesDetails } from "../native";
import { seriesNavigation } from "./organization";

export default function SeriesPanel({
  details,
  current,
  select,
  inReader,
}: {
  details: SeriesDetails;
  current: string | null;
  select: (id: string) => void;
  inReader?: boolean;
}) {
  const { previous, next, unread } = seriesNavigation(details.parts, current);
  const part = details.parts.find((part) => part.articleId === current);
  const duplicates = [
    ...new Set(
      details.parts.filter((part) => part.duplicate).map((part) => part.part),
    ),
  ];
  const navigate = (id: string) => select(id);
  return (
    <section
      className={inReader ? "series-panel reader-series" : "series-panel"}
      aria-label={`${details.name} series`}
    >
      {inReader && (
        <strong>
          {details.name}
          {part && ` · Part ${part.part}`}
        </strong>
      )}
      <p>
        {details.completed} of {details.parts.length} saved articles completed
        {part?.supplemental && " · Supplemental"}
        {part?.duplicate && " · Duplicate part"}
      </p>
      {(details.gapCount > 0 || duplicates.length > 0) && (
        <details>
          <summary>
            {[
              details.gapCount > 0 ? `${details.gapCount} missing` : "",
              duplicates.length > 0
                ? `${duplicates.length} duplicate ${duplicates.length === 1 ? "part" : "parts"}`
                : "",
            ]
              .filter(Boolean)
              .join(" · ")}
          </summary>
          {details.gapCount > 0 && (
            <p>
              Missing parts{" "}
              {details.gaps
                .map(({ start, end }) =>
                  start === end ? start : `${start}–${end}`,
                )
                .join(", ")}
            </p>
          )}
          {duplicates.length > 0 && (
            <p>Duplicate parts {duplicates.join(", ")}</p>
          )}
        </details>
      )}
      {Boolean(previous || next || unread) && (
        <div className="series-actions">
          {previous && (
            <button
              type="button"
              className="button"
              onClick={() => navigate(previous.articleId)}
              title={previous.title}
            >
              <ChevronLeft /> Previous
            </button>
          )}
          {next && (
            <button
              type="button"
              className="button"
              onClick={() => navigate(next.articleId)}
              title={next.title}
            >
              Next <ChevronRight />
            </button>
          )}
          {unread && (
            <button
              type="button"
              className="button"
              onClick={() => navigate(unread.articleId)}
              title={unread.title}
            >
              Next unread
            </button>
          )}
        </div>
      )}
    </section>
  );
}
