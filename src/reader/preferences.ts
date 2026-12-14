import { loadPreference, savePreference, themes } from "../preferences";
import type { Theme } from "../preferences";

const bodyFonts = ["Georgia", "System Serif", "System Sans"] as const;
const codeFonts = ["Menlo", "System Mono"] as const;
const widths = ["narrow", "comfortable", "wide", "custom"] as const;

export type ReaderPreferences = {
  font: (typeof bodyFonts)[number];
  codeFont: (typeof codeFonts)[number];
  size: number;
  lineHeight: number;
  width: (typeof widths)[number];
  customWidth: number;
  spacing: number;
  justify: boolean;
  theme: Theme | "inherit";
};

export const defaults: ReaderPreferences = {
  font: "Georgia",
  codeFont: "Menlo",
  size: 19,
  lineHeight: 1.7,
  width: "comfortable",
  customWidth: 72,
  spacing: 1,
  justify: false,
  theme: "inherit",
};

export const readerLimits = {
  size: { min: 14, max: 30, step: 1 },
  lineHeight: { min: 1.2, max: 2.2, step: 0.1 },
  spacing: { min: 0.4, max: 2, step: 0.1 },
  customWidth: { min: 42, max: 100, step: 1 },
};

export function readerPreferences(value: object): ReaderPreferences {
  const input = value as Partial<ReaderPreferences>;
  function option<T extends string>(
    choices: readonly T[],
    proposed: unknown,
    fallback: T,
  ): T {
    return choices.find((choice) => proposed === choice) ?? fallback;
  }
  function control(key: keyof typeof readerLimits) {
    const number = input[key];
    const { min, max } = readerLimits[key];
    return typeof number === "number" && Number.isFinite(number)
      ? Math.min(max, Math.max(min, number))
      : defaults[key];
  }
  return {
    font: option(bodyFonts, input.font, defaults.font),
    codeFont: option(codeFonts, input.codeFont, defaults.codeFont),
    size: control("size"),
    lineHeight: control("lineHeight"),
    width: option(widths, input.width, defaults.width),
    customWidth: control("customWidth"),
    spacing: control("spacing"),
    justify: input.justify === true,
    theme: option(["inherit", ...themes], input.theme, defaults.theme),
  };
}

export const readPreferences = () =>
  readerPreferences(
    loadPreference<object>(
      "reader-preferences",
      {},
      (value): value is object => !!value && typeof value === "object",
    ),
  );
export const saveReaderPreferences = (preferences: ReaderPreferences) =>
  savePreference("reader-preferences", preferences);

const bodyStacks = {
  Georgia: "Georgia, serif",
  "System Serif": "ui-serif, 'Times New Roman', serif",
  "System Sans": "-apple-system, BlinkMacSystemFont, system-ui, sans-serif",
};
const codeStacks = {
  Menlo: "Menlo, monospace",
  "System Mono": "ui-monospace, SFMono-Regular, monospace",
};
export const appearance = {
  bodyFonts,
  codeFonts,
  widths,
  bodyStacks,
  codeStacks,
};
export function columnWidth(preferences: ReaderPreferences) {
  switch (preferences.width) {
    case "narrow":
      return 55;
    case "comfortable":
      return 72;
    case "wide":
      return 88;
    case "custom":
      return preferences.customWidth;
  }
}
