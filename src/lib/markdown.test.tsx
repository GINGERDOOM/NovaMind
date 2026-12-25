import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { Markdown, isSafeLink, parseBlocks, parseInline } from "./markdown";

describe("markdown parser", () => {
  it("parses fenced code blocks with a language", () => {
    const blocks = parseBlocks("Before\n```ts\nconst x = 1;\n```\nAfter");
    expect(blocks[0]).toEqual({ type: "paragraph", text: "Before" });
    expect(blocks[1]).toEqual({ type: "code", language: "ts", code: "const x = 1;" });
    expect(blocks[2]).toEqual({ type: "paragraph", text: "After" });
  });

  it("parses headings, lists and quotes", () => {
    const blocks = parseBlocks("## Title\n\n- one\n- two\n\n> quoted");
    expect(blocks[0]).toEqual({ type: "heading", level: 2, text: "Title" });
    expect(blocks[1]).toEqual({ type: "list", ordered: false, items: ["one", "two"] });
    expect(blocks[2]).toEqual({ type: "quote", text: "quoted" });
  });

  it("parses ordered lists and tables", () => {
    const blocks = parseBlocks("1. first\n2. second\n\n| A | B |\n| --- | --- |\n| 1 | 2 |");
    expect(blocks[0]).toEqual({ type: "list", ordered: true, items: ["first", "second"] });
    expect(blocks[1]).toEqual({ type: "table", header: ["A", "B"], rows: [["1", "2"]] });
  });

  it("keeps citation markers and inline formatting together", () => {
    const tokens = parseInline("**Bold** and `code` and [1] and *em*");
    expect(tokens.map((token) => token.type)).toEqual(["strong", "text", "code", "text", "citation", "text", "em"]);
  });

  it("refuses unsafe link schemes", () => {
    expect(isSafeLink("https://example.com")).toBe(true);
    expect(isSafeLink("http://example.com")).toBe(true);
    expect(isSafeLink("javascript:alert(1)")).toBe(false);
    expect(isSafeLink("file:///C:/Windows/win.ini")).toBe(false);
  });
});

describe("markdown rendering", () => {
  it("renders text without injecting HTML", () => {
    const html = renderToStaticMarkup(
      <Markdown text={"Hello <script>alert('x')</script> world"} />,
    );
    expect(html).not.toContain("<script>");
    expect(html).toContain("&lt;script&gt;");
  });

  it("renders unsafe links as plain text", () => {
    const html = renderToStaticMarkup(<Markdown text={"[click](javascript:alert(1))"} />);
    expect(html).not.toContain("javascript:");
    expect(html).toContain("click");
  });

  it("renders code blocks with a copy button and escaped content", () => {
    const html = renderToStaticMarkup(<Markdown text={"```html\n<b>bold</b>\n```"} />);
    expect(html).toContain("&lt;b&gt;bold&lt;/b&gt;");
    expect(html).toContain("Copy");
  });

  it("renders citation chips", () => {
    const html = renderToStaticMarkup(<Markdown text={"A claim [2]."} />);
    expect(html).toContain('class="md-citation"');
    expect(html).toContain("2");
  });
});
