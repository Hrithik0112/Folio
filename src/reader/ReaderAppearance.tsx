import { themes } from "../preferences";
import { appearance, defaults, readerLimits } from "./preferences";
import type { ReaderPreferences } from "./preferences";

export default function ReaderAppearance({
  value,
  change,
  id,
}: {
  value: ReaderPreferences;
  change: (value: ReaderPreferences) => void;
  id: string;
}) {
  function range(key: keyof typeof readerLimits, label: string, unit: string) {
    return (
      <label className="reader-setting" key={key}>
        <span>{label}</span>
        <output>
          {value[key]}
          {unit}
        </output>
        <input
          type="range"
          {...readerLimits[key]}
          value={value[key]}
          onChange={(event) =>
            change({ ...value, [key]: Number(event.target.value) })
          }
        />
      </label>
    );
  }
  return (
    <section
      className="reader-popover reader-settings"
      id={id}
      aria-label="Reading appearance"
    >
      <label>
        Text font
        <select
          value={value.font}
          onChange={(event) =>
            change({
              ...value,
              font: event.target.value as ReaderPreferences["font"],
            })
          }
        >
          {appearance.bodyFonts.map((name) => (
            <option key={name}>{name}</option>
          ))}
        </select>
      </label>
      <label>
        Code font
        <select
          value={value.codeFont}
          onChange={(event) =>
            change({
              ...value,
              codeFont: event.target.value as ReaderPreferences["codeFont"],
            })
          }
        >
          {appearance.codeFonts.map((name) => (
            <option key={name}>{name}</option>
          ))}
        </select>
      </label>
      {range("size", "Text size", " px")}
      {range("lineHeight", "Line height", "")}
      {range("spacing", "Paragraph spacing", " em")}
      <label>
        Reading width
        <select
          value={value.width}
          onChange={(event) =>
            change({
              ...value,
              width: event.target.value as ReaderPreferences["width"],
            })
          }
        >
          {appearance.widths.map((width) => (
            <option key={width} value={width}>
              {width[0]?.toUpperCase() + width.slice(1)}
            </option>
          ))}
        </select>
      </label>
      {value.width === "custom" && range("customWidth", "Custom width", " ch")}
      <label>
        Reader theme
        <select
          value={value.theme}
          onChange={(event) =>
            change({
              ...value,
              theme: event.target.value as ReaderPreferences["theme"],
            })
          }
        >
          <option value="inherit">Follow app</option>
          {themes.map((theme) => (
            <option key={theme} value={theme}>
              {theme === "oled"
                ? "OLED"
                : theme[0]?.toUpperCase() + theme.slice(1)}
            </option>
          ))}
        </select>
      </label>
      <label className="reader-check">
        <input
          type="checkbox"
          checked={value.justify}
          onChange={(event) =>
            change({ ...value, justify: event.target.checked })
          }
        />
        Justify paragraphs
      </label>
      <button type="button" className="button" onClick={() => change(defaults)}>
        Restore defaults
      </button>
    </section>
  );
}
