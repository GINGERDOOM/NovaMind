import { Fragment, useMemo, useState, type ReactNode } from "react";

/**
 * A small, safe Markdown renderer.
 *
 * It builds React elements directly — there is no `dangerouslySetInnerHTML` and no
 * HTML parsing, so model output cannot inject markup. Only http(s) links are
 * clickable, and they are opened through the validated `onOpenLink` handler.
 */

export type Block =
  | { type: "heading"; level: number; text: string }
  | { type: "paragraph"; text: string }
  | { type: "code"; language: string; code: string }
  | { type: "list"; ordered: boolean; items: string[] }
  | { type: "quote"; text: string }
  | { type: "rule" }
  | { type: "table"; header: string[]; rows: string[][] };

const FENCE = /^```([\w+-]*)\s*$/;
const HEADING = /^(#{1,6})\s+(.*)$/;
const ORDERED = /^\s*(\d{1,3})[.)]\s+(.*)$/;
const BULLET = /^\s*[-*+]\s+(.*)$/;
const RULE = /^\s*([-*_])\s*\1\s*\1[\s\-*_]*$/;

export function parseBlocks(source: string): Block[] {
  const lines = source.replace(/\r\n/g, "\n").split("\n");
  const blocks: Block[] = [];
  let paragraph: string[] = [];

  const flush = () => {
    if (paragraph.length) {
      blocks.push({ type: "paragraph", text: paragraph.join(" ").trim() });
      paragraph = [];
    }
  };

  for (let i = 0; i < lines.length; i += 1) {
    const line = lines[i];
    const fence = line.match(FENCE);
    if (fence) {
      flush();
      const language = fence[1] || "";
      const code: string[] = [];
      i += 1;
      while (i < lines.length && !/^```\s*$/.test(lines[i])) {
        code.push(lines[i]);
        i += 1;
      }
      blocks.push({ type: "code", language, code: code.join("\n") });
      continue;
    }
    if (!line.trim()) {
      flush();
      continue;
    }
    if (RULE.test(line)) {
      flush();
      blocks.push({ type: "rule" });
      continue;
    }
    const heading = line.match(HEADING);
    if (heading) {
      flush();
      blocks.push({ type: "heading", level: heading[1].length, text: heading[2].trim() });
      continue;
    }
    if (/^>\s?/.test(line)) {
      flush();
      const quote: string[] = [];
      while (i < lines.length && /^>\s?/.test(lines[i])) {
        quote.push(lines[i].replace(/^>\s?/, ""));
        i += 1;
      }
      i -= 1;
      blocks.push({ type: "quote", text: quote.join(" ").trim() });
      continue;
    }
    if (BULLET.test(line) || ORDERED.test(line)) {
      flush();
      const ordered = ORDERED.test(line);
      const items: string[] = [];
      while (i < lines.length) {
        const current = lines[i];
        const match = ordered ? current.match(ORDERED) : current.match(BULLET);
        if (match) {
          items.push((ordered ? match[2] : match[1]).trim());
          i += 1;
          continue;
        }
        if (!current.trim()) break;
        // Continuation line for the previous item.
        if (items.length && /^\s{2,}\S/.test(current)) {
          items[items.length - 1] += ` ${current.trim()}`;
          i += 1;
          continue;
        }
        break;
      }
      i -= 1;
      blocks.push({ type: "list", ordered, items });
      continue;
    }
    if (line.includes("|") && i + 1 < lines.length && /^\s*\|?[\s:-]+\|[\s:|-]*$/.test(lines[i + 1])) {
      flush();
      const header = splitRow(line);
      i += 2;
      const rows: string[][] = [];
      while (i < lines.length && lines[i].includes("|") && lines[i].trim()) {
        rows.push(splitRow(lines[i]));
        i += 1;
      }
      i -= 1;
      blocks.push({ type: "table", header, rows });
      continue;
    }
    paragraph.push(line.trim());
  }
  flush();
  return blocks;
}

function splitRow(line: string): string[] {
  return line
    .trim()
    .replace(/^\|/, "")
    .replace(/\|$/, "")
    .split("|")
    .map((cell) => cell.trim());
}

const SAFE_URL = /^https?:\/\//i;

type InlineToken =
  | { type: "text"; value: string }
  | { type: "code"; value: string }
  | { type: "strong"; value: string }
  | { type: "em"; value: string }
  | { type: "link"; label: string; url: string }
  | { type: "citation"; value: string };

/** Exposed for tests: does this URL get rendered as a link? */
export function isSafeLink(url: string): boolean {
  return SAFE_URL.test(url.trim());
}

export function parseInline(source: string): InlineToken[] {
  const tokens: InlineToken[] = [];
  let buffer = "";
  let index = 0;

  const flushText = () => {
    if (buffer) {
      tokens.push({ type: "text", value: buffer });
      buffer = "";
    }
  };

  while (index < source.length) {
    const rest = source.slice(index);
    const code = rest.match(/^`([^`]+)`/);
    if (code) {
      flushText();
      tokens.push({ type: "code", value: code[1] });
      index += code[0].length;
      continue;
    }
    const strong = rest.match(/^\*\*([^*]+)\*\*/);
    if (strong) {
      flushText();
      tokens.push({ type: "strong", value: strong[1] });
      index += strong[0].length;
      continue;
    }
    const italic = rest.match(/^\*([^*\n]+)\*/);
    if (italic) {
      flushText();
      tokens.push({ type: "em", value: italic[1] });
      index += italic[0].length;
      continue;
    }
    const link = rest.match(/^\[([^\]]+)\]\(([^)\s]+)\)/);
    if (link) {
      flushText();
      tokens.push({ type: "link", label: link[1], url: link[2] });
      index += link[0].length;
      continue;
    }
    const citation = rest.match(/^\[(\d{1,2})\]/);
    if (citation) {
      flushText();
      tokens.push({ type: "citation", value: citation[1] });
      index += citation[0].length;
      continue;
    }
    buffer += source[index];
    index += 1;
  }
  flushText();
  return tokens;
}

interface MarkdownProps {
  text: string;
  onOpenLink?: (url: string) => void;
}

export function Markdown({ text, onOpenLink }: MarkdownProps) {
  const blocks = useMemo(() => parseBlocks(text), [text]);
  return (
    <div className="md">
      {blocks.map((block, index) => (
        <BlockView key={index} block={block} onOpenLink={onOpenLink} />
      ))}
    </div>
  );
}

function Inline({ text, onOpenLink }: { text: string; onOpenLink?: (url: string) => void }) {
  const tokens = useMemo(() => parseInline(text), [text]);
  return (
    <>
      {tokens.map((token, index) => {
        switch (token.type) {
          case "code":
            return (
              <code key={index} className="md-code">
                {token.value}
              </code>
            );
          case "strong":
            return <strong key={index}>{token.value}</strong>;
          case "em":
            return <em key={index}>{token.value}</em>;
          case "citation":
            return (
              <span key={index} className="md-citation" title={`Source ${token.value}`}>
                {token.value}
              </span>
            );
          case "link":
            if (!isSafeLink(token.url)) {
              return <Fragment key={index}>{token.label}</Fragment>;
            }
            return (
              <a
                key={index}
                className="md-link"
                href={token.url}
                rel="noreferrer noopener"
                onClick={(event) => {
                  event.preventDefault();
                  onOpenLink?.(token.url);
                }}
              >
                {token.label}
              </a>
            );
          default:
            return <Fragment key={index}>{token.value}</Fragment>;
        }
      })}
    </>
  );
}

function BlockView({ block, onOpenLink }: { block: Block; onOpenLink?: (url: string) => void }) {
  switch (block.type) {
    case "heading": {
      const level = Math.min(block.level + 1, 6) as 2 | 3 | 4 | 5 | 6;
      return level === 2 ? (
        <h2 className="md-h">
          <Inline text={block.text} onOpenLink={onOpenLink} />
        </h2>
      ) : level === 3 ? (
        <h3 className="md-h">
          <Inline text={block.text} onOpenLink={onOpenLink} />
        </h3>
      ) : (
        <h4 className="md-h">
          <Inline text={block.text} onOpenLink={onOpenLink} />
        </h4>
      );
    }
    case "paragraph":
      return (
        <p className="md-p">
          <Inline text={block.text} onOpenLink={onOpenLink} />
        </p>
      );
    case "code":
      return <CodeBlock language={block.language} code={block.code} />;
    case "list":
      return block.ordered ? (
        <ol className="md-list">
          {block.items.map((item, index) => (
            <li key={index}>
              <Inline text={item} onOpenLink={onOpenLink} />
            </li>
          ))}
        </ol>
      ) : (
        <ul className="md-list">
          {block.items.map((item, index) => (
            <li key={index}>
              <Inline text={item} onOpenLink={onOpenLink} />
            </li>
          ))}
        </ul>
      );
    case "quote":
      return (
        <blockquote className="md-quote">
          <Inline text={block.text} onOpenLink={onOpenLink} />
        </blockquote>
      );
    case "rule":
      return <hr className="md-rule" />;
    case "table":
      return (
        <div className="md-table-wrap">
          <table className="md-table">
            <thead>
              <tr>
                {block.header.map((cell, index) => (
                  <th key={index}>
                    <Inline text={cell} onOpenLink={onOpenLink} />
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {block.rows.map((row, rowIndex) => (
                <tr key={rowIndex}>
                  {row.map((cell, cellIndex) => (
                    <td key={cellIndex}>
                      <Inline text={cell} onOpenLink={onOpenLink} />
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      );
    default:
      return null;
  }
}

function CodeBlock({ language, code }: { language: string; code: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <div className="md-codeblock">
      <div className="md-codeblock-head">
        <span>{language || "text"}</span>
        <button
          type="button"
          className="ghost-button tiny"
          onClick={async () => {
            try {
              await navigator.clipboard.writeText(code);
              setCopied(true);
              setTimeout(() => setCopied(false), 1500);
            } catch {
              setCopied(false);
            }
          }}
        >
          {copied ? "Copied" : "Copy"}
        </button>
      </div>
      <pre>
        <code>{code}</code>
      </pre>
    </div>
  );
}

export function MarkdownInline({ text, onOpenLink }: MarkdownProps): ReactNode {
  return <Inline text={text} onOpenLink={onOpenLink} />;
}
