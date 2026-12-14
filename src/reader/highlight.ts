import {
  createBundledHighlighter,
  createSingletonShorthands,
} from "shiki/core";
import { createJavaScriptRegexEngine } from "shiki/engine/javascript";

const langs = {
  javascript: () => import("@shikijs/langs/javascript"),
  typescript: () => import("@shikijs/langs/typescript"),
  jsx: () => import("@shikijs/langs/jsx"),
  tsx: () => import("@shikijs/langs/tsx"),
  python: () => import("@shikijs/langs/python"),
  rust: () => import("@shikijs/langs/rust"),
  go: () => import("@shikijs/langs/go"),
  java: () => import("@shikijs/langs/java"),
  c: () => import("@shikijs/langs/c"),
  cpp: () => import("@shikijs/langs/cpp"),
  css: () => import("@shikijs/langs/css"),
  html: () => import("@shikijs/langs/html"),
  json: () => import("@shikijs/langs/json"),
  shellscript: () => import("@shikijs/langs/shellscript"),
  sql: () => import("@shikijs/langs/sql"),
  yaml: () => import("@shikijs/langs/yaml"),
  markdown: () => import("@shikijs/langs/markdown"),
};

type Language = keyof typeof langs;
const aliases = new Map<string, Language>([
  ["js", "javascript"],
  ["ts", "typescript"],
  ["py", "python"],
  ["rs", "rust"],
  ["sh", "shellscript"],
  ["bash", "shellscript"],
  ["zsh", "shellscript"],
  ["yml", "yaml"],
  ["md", "markdown"],
  ["c++", "cpp"],
]);

const highlighter = createBundledHighlighter({
  langs,
  themes: {
    "github-light": () => import("@shikijs/themes/github-light"),
    "github-dark": () => import("@shikijs/themes/github-dark"),
  },
  engine: () =>
    createJavaScriptRegexEngine({ target: "ES2018", forgiving: true }),
});
const { codeToTokensWithThemes } = createSingletonShorthands(highlighter);

export async function highlight(code: string, language: string) {
  const candidate = language.toLowerCase();
  const lang =
    aliases.get(candidate) ??
    (Object.prototype.hasOwnProperty.call(langs, candidate)
      ? (candidate as Language)
      : undefined);
  if (!lang) return null;
  const lines = await codeToTokensWithThemes(code, {
    lang,
    themes: { light: "github-light", dark: "github-dark" },
  });
  return lines.map((line) =>
    line.map(({ content, variants }) => ({
      content,
      light: variants.light?.color,
      dark: variants.dark?.color,
    })),
  );
}
