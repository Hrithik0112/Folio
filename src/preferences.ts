export const themes = ["system", "light", "dark", "sepia", "oled"] as const;
export type Theme = (typeof themes)[number];
export type Pane = "navigation" | "list";

export const limits = {
  navigation: { min: 180, max: 320, initial: 220 },
  list: { min: 224, max: 430, initial: 300 },
};

export function paneWidth(pane: Pane, width: number) {
  const { min, max, initial } = limits[pane];
  return Number.isFinite(width) ? Math.min(max, Math.max(min, width)) : initial;
}

export function loadPreference<T>(
  key: string,
  fallback: T,
  validate: (value: unknown) => value is T,
): T {
  try {
    const saved: unknown = JSON.parse(
      localStorage.getItem(`folio.${key}`) ?? "null",
    );
    return validate(saved) ? saved : fallback;
  } catch {
    return fallback;
  }
}

export function savePreference(key: string, value: unknown) {
  try {
    localStorage.setItem(`folio.${key}`, JSON.stringify(value));
  } catch {
    // Preferences remain usable for the current session.
  }
}
