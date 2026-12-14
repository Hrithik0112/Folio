import { useEffect, useRef, useState } from "react";
import { ArchiveRestore, Download, RefreshCw } from "lucide-react";
import CatalogDialog from "../catalog/CatalogDialog";
import {
  createBackup,
  discardRestore,
  errorMessage,
  previewRestore,
  rebuildIndex,
  restoreBackup,
} from "../native";
import type { BackupPreview, Job, RestorePolicy } from "../native";

export default function LibraryMaintenance({
  vaultId,
  allowRebuild,
  onRebuild,
  onRestore,
  close,
}: {
  vaultId: string;
  allowRebuild: boolean;
  onRebuild: (job: Job) => void;
  onRestore: () => void;
  close: () => void;
}) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [preview, setPreview] = useState<BackupPreview | null>(null);
  const [policy, setPolicy] = useState<RestorePolicy>("keepExisting");
  const token = useRef<string | null>(null);

  useEffect(() => {
    return () => {
      if (token.current) void discardRestore(token.current).catch(() => {});
    };
  }, []);

  async function run(action: () => Promise<void>) {
    if (busy) return;
    setBusy(true);
    setError("");
    setNotice("");
    try {
      await action();
    } catch (failure) {
      setError(errorMessage(failure));
    } finally {
      setBusy(false);
    }
  }

  return (
    <CatalogDialog
      title="Library maintenance"
      close={() => {
        if (!busy) close();
      }}
      className="maintenance-dialog"
    >
      <div className="catalog-dialog-body catalog-stack" aria-busy={busy}>
        <section className="maintenance-action">
          <div>
            <h3>Metadata backup</h3>
            <p>
              Save topics, tags, collections, series, favorites, and reading
              positions. Back up your Markdown and images separately.
            </p>
          </div>
          <button
            type="button"
            className="button"
            disabled={busy}
            onClick={() =>
              void run(async () => {
                const result = await createBackup(vaultId);
                if (result)
                  setNotice(
                    `Backup saved for ${result.articles} ${result.articles === 1 ? "article" : "articles"}.`,
                  );
              })
            }
          >
            <Download /> Export backup
          </button>
        </section>
        <section className="maintenance-action">
          <div>
            <h3>Restore metadata</h3>
            <p>
              Preview which articles match before restoring. Markdown files and
              images stay in place.
            </p>
          </div>
          <button
            type="button"
            className="button"
            disabled={busy}
            onClick={() =>
              void run(async () => {
                const result = await previewRestore(vaultId);
                if (result) {
                  token.current = result.token;
                  setPreview(result);
                  setPolicy("keepExisting");
                }
              })
            }
          >
            <ArchiveRestore /> Preview backup
          </button>
        </section>
        {preview && (
          <section className="restore-preview">
            <h3>{preview.summary.vaultName}</h3>
            <p>
              {preview.matched} matched · {preview.unmatched} unmatched ·{" "}
              {preview.withExistingMetadata} with existing metadata
            </p>
            <p>
              {preview.summary.organizers} topics, tags, collections, and series
              in the backup. Unmatched articles are skipped.
            </p>
            <label>
              When a match already has metadata
              <select
                value={policy}
                disabled={busy}
                onChange={(event) =>
                  setPolicy(event.target.value as RestorePolicy)
                }
              >
                <option value="keepExisting">Keep existing values</option>
                <option value="restoreSaved">
                  Use saved reading state, topic, and series part
                </option>
              </select>
            </label>
            <div className="empty-actions">
              <button
                type="button"
                className="button primary"
                disabled={busy}
                onClick={() =>
                  void run(async () => {
                    // A restore attempt consumes the preview. A new preview is needed if it fails.
                    setPreview(null);
                    const matched = await restoreBackup(
                      vaultId,
                      preview.token,
                      policy,
                    );
                    token.current = null;
                    onRestore();
                    setNotice(
                      `Restore completed for ${matched} ${matched === 1 ? "article" : "articles"}.`,
                    );
                  })
                }
              >
                Restore metadata
              </button>
              <button
                type="button"
                className="button"
                disabled={busy}
                onClick={() => {
                  setPreview(null);
                  token.current = null;
                  void discardRestore(preview.token).catch(() => {});
                }}
              >
                Cancel preview
              </button>
            </div>
          </section>
        )}
        <section className="maintenance-action">
          <div>
            <h3>Search index</h3>
            <p>
              Rebuild full-text search from your Markdown while keeping
              organization and reading state.
            </p>
          </div>
          <button
            type="button"
            className="button"
            disabled={busy || !allowRebuild}
            onClick={() =>
              void run(async () => {
                onRebuild(await rebuildIndex(vaultId));
                close();
              })
            }
          >
            <RefreshCw /> Rebuild search
          </button>
        </section>
        {notice && (
          <p role="status" className="maintenance-notice">
            {notice}
          </p>
        )}
        {error && (
          <p role="alert" className="catalog-error">
            {error}
          </p>
        )}
      </div>
    </CatalogDialog>
  );
}
