import { createElement, Fragment } from "react";
import type { ReactNode } from "react";

import { t } from "../i18n";
import type { Markdown } from "../ipc/generated/Markdown";
import type { MdNode } from "../ipc/generated/MdNode";
import type { MdTag } from "../ipc/generated/MdTag";

/** The dialog's title is an h3, so a file's first heading level is the one below it. */
const headingTag = (level: number) => (level === 1 ? "h4" : level === 2 ? "h5" : "h6");

const CONTAINERS: Record<Exclude<MdTag, "table" | "head_row" | "row">, "p" | "blockquote" | "li" | "em" | "strong" | "del"> = {
  paragraph: "p",
  quote: "blockquote",
  item: "li",
  emphasis: "em",
  strong: "strong",
  strike: "del",
};

/** The nodes in their order, as fixed children: the tree never changes once it is shown. */
function all(nodes: MdNode[], show: (node: MdNode) => ReactNode = one): ReactNode {
  return createElement(Fragment, null, ...nodes.map(show));
}

function cells(row: MdNode | undefined, Tag: "th" | "td"): ReactNode {
  if (row?.t !== "group") return null;
  return (
    <tr>
      {all(row.children, (c) => c.t === "cell" && (
        <Tag scope={Tag === "th" ? "col" : undefined} className={c.align ? `md-${c.align}` : undefined}>
          {all(c.children)}
        </Tag>
      ))}
    </tr>
  );
}

function one(node: MdNode): ReactNode {
  switch (node.t) {
    case "text":
      return node.text;
    case "code":
      return <code>{node.text}</code>;
    case "code_block":
      return <pre>{node.text}</pre>;
    case "html":
      return <code className="md-html">{node.text}</code>;
    case "break":
      return <br />;
    case "rule":
      return <hr />;
    case "task":
      return (
        <span className="md-task">
          <span aria-hidden="true">{node.checked ? "☑" : "☐"}</span>
          <span className="sr-only">{t(node.checked ? "preview.taskDone" : "preview.taskOpen")}</span>
        </span>
      );
    case "image":
      return <span className="md-image">{node.alt === "" ? t("preview.picture") : t("preview.pictureOf", { name: node.alt })}</span>;
    case "heading": {
      const Tag = headingTag(node.level);
      return <Tag className={`md-heading md-h${node.level}`}>{all(node.children)}</Tag>;
    }
    case "link":
      return (
        <span className="md-link" title={node.url}>
          {all(node.children)}
        </span>
      );
    case "list":
      return node.start === null ? <ul>{all(node.children)}</ul> : <ol start={node.start}>{all(node.children)}</ol>;
    case "cell":
      return all(node.children);
    case "group": {
      if (node.tag === "table") {
        return (
          <div className="md-table">
            <table>
              <thead>{cells(node.children[0], "th")}</thead>
              <tbody>{all(node.children.slice(1), (r) => cells(r, "td"))}</tbody>
            </table>
          </div>
        );
      }
      if (node.tag === "head_row" || node.tag === "row") return all(node.children);
      const Tag = CONTAINERS[node.tag];
      return <Tag>{all(node.children)}</Tag>;
    }
  }
}

/** Whether something in the file would open or load elsewhere, and does not here. */
function pointsOut(nodes: MdNode[]): boolean {
  return nodes.some((n) => n.t === "link" || n.t === "image" || ("children" in n && pointsOut(n.children)));
}

/**
 * A Markdown file rendered (owner request 2026-12-24). Rust parsed it into a fixed tree
 * (src-tauri/src/markdown.rs); every string in it is a text node here. A link is not an anchor
 * and an image is only its description, so nothing in the file can open or load anything.
 */
export function Rendered({ markdown, label }: { markdown: Markdown; label: string }) {
  return (
    <>
      {/* Focusable, so the keyboard can scroll it. */}
      <div className="preview-markdown" tabIndex={0} role="group" aria-label={label} data-testid="preview-markdown">
        {all(markdown.nodes)}
      </div>
      {pointsOut(markdown.nodes) && (
        <p role="note" className="note" data-testid="preview-inert">
          {t("preview.inert")}
        </p>
      )}
    </>
  );
}
