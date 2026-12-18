import { syntaxTree } from "@codemirror/language";
import {
  Decoration,
  WidgetType,
  ViewPlugin,
  type EditorView,
  type ViewUpdate,
  type DecorationSet,
} from "@codemirror/view";
import type { Range } from "@codemirror/state";

class MarkerWidget extends WidgetType {
  constructor(readonly symbol: string) {
    super();
  }
  eq(other: MarkerWidget) {
    return other.symbol === this.symbol;
  }
  toDOM() {
    const element = document.createElement("span");
    element.className = "md-marker";
    element.textContent = this.symbol;
    element.setAttribute("aria-hidden", "true");
    return element;
  }
  ignoreEvent() {
    return false;
  }
}

// Decorations never rewrite the document. IME, selection, copy and history remain native to CodeMirror.
export function markdownDecorations(view: EditorView): DecorationSet {
  const { state } = view,
    ranges: Range<Decoration>[] = [];
  const active = (from: number, to: number) =>
    state.selection.ranges.some((s) => {
      const start = state.doc.lineAt(s.from).from,
        end = state.doc.lineAt(s.to).to;
      return from <= end && to >= start;
    });
  const lines = new Set<number>();
  syntaxTree(state).iterate({
    enter(node) {
      const { name, from, to } = node;
      if (/^ATXHeading/.test(name)) {
        const start = state.doc.lineAt(from).from;
        if (!lines.has(start)) {
          lines.add(start);
          ranges.push(
            Decoration.line({
              class: `md-heading md-heading-${name.slice(-1)}`,
            }).range(start),
          );
        }
      }
      if (name === "StrongEmphasis")
        ranges.push(Decoration.mark({ class: "md-strong" }).range(from, to));
      if (name === "Emphasis")
        ranges.push(Decoration.mark({ class: "md-emphasis" }).range(from, to));
      if (name === "InlineCode")
        ranges.push(
          Decoration.mark({ class: "md-inline-code" }).range(from, to),
        );
      if (name === "Link")
        ranges.push(Decoration.mark({ class: "md-link" }).range(from, to));
      // Entire fenced blocks stay raw and readable; no HTML or external images are executed.
      if (["FencedCode", "CodeBlock", "HTMLBlock"].includes(name)) return false;
      if (!view.composing && !active(from, to)) {
        if (name === "TaskMarker")
          ranges.push(
            Decoration.replace({
              widget: new MarkerWidget(
                state.doc.sliceString(from, to).toLowerCase().includes("x")
                  ? "☑"
                  : "☐",
              ),
            }).range(from, to),
          );
        if (name === "ListMark")
          ranges.push(
            Decoration.replace(
              node.node.parent?.getChild("Task")
                ? {}
                : { widget: new MarkerWidget("•") },
            ).range(from, to),
          );
        if (name === "QuoteMark")
          ranges.push(
            Decoration.replace({ widget: new MarkerWidget("│") }).range(
              from,
              to,
            ),
          );
        if (name === "LinkMark" || name === "URL")
          ranges.push(Decoration.replace({}).range(from, to));
      }
      if (
        !view.composing &&
        !active(from, to) &&
        ["HeaderMark", "EmphasisMark", "CodeMark"].includes(name)
      ) {
        let end = to;
        if (name === "HeaderMark" && state.doc.sliceString(to, to + 1) === " ")
          end++;
        ranges.push(Decoration.replace({}).range(from, end));
      }
    },
  });
  return Decoration.set(ranges, true);
}
export const liveMarkdown = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;
    constructor(view: EditorView) {
      this.decorations = markdownDecorations(view);
    }
    update(update: ViewUpdate) {
      if (
        update.docChanged ||
        update.selectionSet ||
        update.viewportChanged ||
        syntaxTree(update.startState) !== syntaxTree(update.state)
      )
        this.decorations = markdownDecorations(update.view);
    }
  },
  { decorations: (plugin) => plugin.decorations },
);
