import { useState } from "react";
import CatalogDialog from "../catalog/CatalogDialog";
import { annotationColors, changeAnnotation, errorMessage } from "../native";
import type { Annotation, AnnotationAnchor, AnnotationColor } from "../native";

type Props = {
  vaultId: string;
  close: () => void;
  changed: () => void;
} & (
  | { item: Annotation; anchor?: never; articleId?: never }
  | { item?: never; anchor: AnnotationAnchor; articleId: string }
);

export default function AnnotationEditor(props: Props) {
  const { vaultId, item, anchor, articleId, close, changed } = props;
  const [color, setColor] = useState<AnnotationColor>(item?.color ?? "yellow");
  const [note, setNote] = useState(item?.note ?? "");
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState("");

  async function save() {
    setBusy(true);
    setFailure("");
    try {
      await changeAnnotation(
        vaultId,
        item
          ? { type: "update", id: item.id, color, note }
          : { type: "create", articleId, anchor, color, note },
      );
      changed();
      close();
    } catch (error) {
      setFailure(errorMessage(error));
    } finally {
      setBusy(false);
    }
  }

  return (
    <CatalogDialog
      title={item ? "Edit highlight" : "Add highlight"}
      className="annotation-editor"
      close={() => {
        if (!busy) close();
      }}
    >
      <form
        className="catalog-dialog-body catalog-stack"
        onSubmit={(event) => {
          event.preventDefault();
          if (!busy) void save();
        }}
      >
        <blockquote>{item ? item.anchor.quote : anchor?.quote}</blockquote>
        <label>
          Color
          <select
            value={color}
            onChange={(event) =>
              setColor(event.target.value as AnnotationColor)
            }
          >
            {annotationColors.map((choice) => (
              <option key={choice} value={choice}>
                {choice.charAt(0).toUpperCase() + choice.slice(1)}
              </option>
            ))}
          </select>
        </label>
        <label>
          Note
          <textarea
            value={note}
            maxLength={8_000}
            rows={5}
            onChange={(event) => setNote(event.target.value)}
          />
        </label>
        {failure && (
          <p className="catalog-error" role="alert">
            {failure}
          </p>
        )}
        <div className="annotation-actions">
          <button
            className="button"
            type="button"
            disabled={busy}
            onClick={close}
          >
            Cancel
          </button>
          <button className="button primary" type="submit" disabled={busy}>
            {busy ? "Saving…" : "Save highlight"}
          </button>
        </div>
      </form>
    </CatalogDialog>
  );
}
