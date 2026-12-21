import MarkdownIt from "markdown-it";
import { tasklist } from "@mdit/plugin-tasklist";

const markdown = new MarkdownIt({ html: false, breaks: true }).use(tasklist);

// Keep rendered blocks tied to the editor's source lines during mode changes.
markdown.core.ruler.push("memo_source_lines", ({ tokens }) => {
  for (const token of tokens) {
    if (token.map && token.tag && !token.hidden) {
      token.attrSet("data-memo-line", String(token.map[0] + 1));
      token.attrSet("data-memo-end", String(token.map[1]));
    }
    for (const child of token.children ?? []) {
      if (child.type === "image") {
        child.attrSet("loading", "lazy");
        child.attrSet("referrerpolicy", "no-referrer");
      }
    }
  }
});

export function renderMemoMarkdown(source: string): string {
  return markdown.render(source);
}
