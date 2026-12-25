/** Shows the Markdown files of the project: headings, paragraphs, lists,
 *  tables, bold text, code and links. */
import { openUrl } from "@tauri-apps/plugin-opener";
import { Fragment, type ReactNode } from "react";

import { attempt } from "../state/ui";

const INLINE = /\*\*(.+?)\*\*|`(.+?)`|\[(.+?)\]\((https:\/\/[^)]+)\)/g;

function inline(text: string): ReactNode[] {
  const parts: ReactNode[] = [];
  let end = 0;
  for (const match of text.matchAll(INLINE)) {
    const [all, bold, code, label, url] = match;
    if (match.index > end) parts.push(text.slice(end, match.index));
    end = match.index + all.length;
    if (bold) parts.push(<strong key={end}>{bold}</strong>);
    else if (code) parts.push(<code key={end}>{code}</code>);
    else {
      parts.push(
        <button
          key={end}
          type="button"
          role="link"
          className="text-link"
          title={url}
          onClick={() => void attempt(openUrl(url))}
        >
          {label}
        </button>,
      );
    }
  }
  if (end < text.length) parts.push(text.slice(end));
  return parts;
}

const cells = (row: string) => row.replace(/^\||\|$/g, "").split("|").map((cell) => cell.trim());

function block(text: string, key: number): ReactNode {
  const lines = text.split("\n");
  // The title is shown by the page around it.
  if (text.startsWith("# ")) return null;
  if (text.startsWith("## ")) return <h3 key={key}>{text.slice(3)}</h3>;
  if (text.startsWith("- ")) {
    return (
      <ul key={key}>
        {lines.map((line, i) => (
          <li key={i}>{inline(line.slice(2))}</li>
        ))}
      </ul>
    );
  }
  if (text.startsWith("|")) {
    const [head, , ...rows] = lines;
    return (
      <table key={key}>
        <thead>
          <tr>
            {cells(head).map((cell) => (
              <th key={cell} scope="col">
                {cell}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map((row) => (
            <tr key={row}>
              {cells(row).map((cell, i) => (
                <td key={i}>{inline(cell)}</td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    );
  }
  return <p key={key}>{inline(text)}</p>;
}

export function Document({ text }: { text: string }) {
  const blocks = text.replace(/\r\n/g, "\n").trim().split(/\n{2,}/);
  return <div className="document">{blocks.map((b, i) => <Fragment key={i}>{block(b, i)}</Fragment>)}</div>;
}
