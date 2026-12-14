import { Upload } from "lucide-react";
import type { DuplicatePolicy, ImportReport } from "./native";

export function ImportControls({
  disabled,
  policy,
  onPolicy,
  onStart,
}: {
  disabled: boolean;
  policy: DuplicatePolicy;
  onPolicy: (policy: DuplicatePolicy) => void;
  onStart: (folder: boolean) => void;
}) {
  return (
    <details className="import-controls">
      <summary className="button">
        <Upload /> Import
      </summary>
      <div className="import-menu">
        <label>
          If an article already exists
          <select
            value={policy}
            disabled={disabled}
            onChange={(event) =>
              onPolicy(event.target.value as DuplicatePolicy)
            }
          >
            <option value="skip">Skip it</option>
            <option value="keep">Keep both</option>
            <option value="update">Update imported copy</option>
          </select>
        </label>
        <button
          type="button"
          className="button primary"
          disabled={disabled}
          onClick={() => onStart(false)}
        >
          Choose Markdown or ZIP
        </button>
        <button
          type="button"
          className="button"
          disabled={disabled}
          onClick={() => onStart(true)}
        >
          Choose folders
        </button>
      </div>
    </details>
  );
}

export function ImportPanel({
  report,
  choosing,
  onDismissOrCancel,
  onRetry,
}: {
  report: ImportReport;
  choosing: boolean;
  onDismissOrCancel: () => void;
  onRetry: () => void;
}) {
  const running = report.status === "running";
  return (
    <section className="import-panel" aria-label="Import results">
      <div className="import-panel-heading">
        <strong>
          {running
            ? "Importing"
            : report.status === "cancelled"
              ? "Import cancelled"
              : "Import finished"}
        </strong>
        <span role="status">
          {running && `${report.queued} pending · `}
          {report.completed} imported · {report.skipped} skipped ·{" "}
          {report.failed} failed
        </span>
        <div className="import-actions">
          {!running && report.retryable > 0 && (
            <button
              type="button"
              className="button"
              disabled={choosing}
              onClick={onRetry}
            >
              Retry failed
            </button>
          )}
          <button type="button" className="button" onClick={onDismissOrCancel}>
            {running ? "Cancel import" : "Dismiss"}
          </button>
        </div>
      </div>
      {running && report.importing && (
        <p className="import-current">{report.importing}</p>
      )}
      {report.items.length > 0 && (
        <details className="import-details">
          <summary>Recent items</summary>
          <ul>
            {report.items.map((item, index) => (
              <li key={`${index}-${item.name}`} data-outcome={item.outcome}>
                <strong>{item.name}</strong>
                <span>{item.detail}</span>
              </li>
            ))}
          </ul>
        </details>
      )}
    </section>
  );
}
