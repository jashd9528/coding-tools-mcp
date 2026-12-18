import katex from "katex";

function escapeHtml(text: string): string {
  return text
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
}

function renderKatex(expr: string, displayMode: boolean): string {
  try {
    return katex.renderToString(expr.trim(), {
      displayMode,
      throwOnError: false,
      strict: false,
      trust: false,
      output: "htmlAndMathml",
    });
  } catch {
    return `<code>${escapeHtml(expr)}</code>`;
  }
}

function renderInline(raw: string): string {
  const tokens: string[] = [];
  const stash = (html: string) => {
    const idx = tokens.length;
    tokens.push(html);
    return `@@DOTTOK${idx}@@`;
  };

  let s = raw;

  // 1. Protect inline code first
  s = s.replace(/`([^`\n]+)`/g, (_m, code: string) =>
    stash(`<code class="dot-md-inline-code">${escapeHtml(code)}</code>`),
  );

  // 2. Display math inside a single paragraph: \[ ... \] or $$ ... $$
  s = s.replace(/\\\[([\s\S]+?)\\\]/g, (_m, expr: string) =>
    stash(`<div class="dot-md-math-block">${renderKatex(expr, true)}</div>`),
  );
  s = s.replace(/\$\$([\s\S]+?)\$\$/g, (_m, expr: string) =>
    stash(`<div class="dot-md-math-block">${renderKatex(expr, true)}</div>`),
  );

  // 3. Inline math: \( ... \) and $ ... $ (avoiding currency like $100)
  s = s.replace(/\\\(([\s\S]+?)\\\)/g, (_m, expr: string) =>
    stash(`<span class="dot-md-math-inline">${renderKatex(expr, false)}</span>`),
  );
  s = s.replace(/(^|[^\\$])\$(?!\s)([^$\n]+?)(?<!\s)\$(?!\d)/g, (_m, lead: string, expr: string) => {
    // Skip plain numeric currency like $100 or $12.50
    if (/^\d+(?:[.,]\d+)?$/.test(expr.trim())) return `${lead}$${expr}$`;
    return `${lead}${stash(`<span class="dot-md-math-inline">${renderKatex(expr, false)}</span>`)}`;
  });

  // 4. Escape all remaining raw HTML to guarantee XSS safety
  s = escapeHtml(s);

  // 5. Markdown links [label](https://...)
  s = s.replace(/\[([^\]]+)\]\((https?:\/\/[^\s)]+)\)/g, (_m, label: string, url: string) =>
    stash(`<a class="dot-md-link" href="${url}" target="_blank" rel="noopener noreferrer">${label}</a>`),
  );

  // 5b. Bare https:// / http:// URLs (trimming trailing sentence punctuation)
  s = s.replace(
    /(^|[\s(（【《：:])(https?:\/\/[^\s<>"'）)】》\u3000-\u303F\uFF00-\uFFEF]+)/g,
    (_m, lead: string, rawUrl: string) => {
      const trimmed = rawUrl.replace(/[.,;:!?]+$/, "");
      const suffix = rawUrl.slice(trimmed.length);
      return `${lead}${stash(`<a class="dot-md-link" href="${trimmed}" target="_blank" rel="noopener noreferrer" title="${trimmed}">${trimmed}</a>`)}${suffix}`;
    },
  );

  // 6. Strong, emphasis, strikethrough
  s = s.replace(/\*\*([\s\S]+?)\*\*/g, "<strong>$1</strong>");
  s = s.replace(/~~([^~\n]+?)~~/g, "<del>$1</del>");
  s = s.replace(/(^|[^\w*])\*([^*\n]+?)\*(?!\*)/g, "$1<em>$2</em>");

  // 7. Restore stashed tokens (loop in case math was inside bold/italic)
  for (let pass = 0; pass < 3; pass++) {
    if (!s.includes("@@DOTTOK")) break;
    s = s.replace(/@@DOTTOK(\d+)@@/g, (_m, idx: string) => tokens[Number(idx)] ?? "");
  }
  return s;
}

function renderTableBlock(lines: string[]): string {
  const splitRow = (line: string) =>
    line
      .trim()
      .replace(/^\|/, "")
      .replace(/\|$/, "")
      .split("|")
      .map((cell) => renderInline(cell.trim()));
  const header = splitRow(lines[0]);
  const rows = lines.slice(2).map(splitRow);
  const thead = `<thead><tr>${header.map((h) => `<th>${h}</th>`).join("")}</tr></thead>`;
  const tbody = `<tbody>${rows.map((r) => `<tr>${r.map((c) => `<td>${c}</td>`).join("")}</tr>`).join("")}</tbody>`;
  return `<div class="dot-md-table-wrap"><table class="dot-md-table">${thead}${tbody}</table></div>`;
}

/**
 * Renders ChatGPT/Dot Markdown + LaTeX (`\(...\)`, `\[...\]`, `$...$`, `$$...$$`)
 * into XSS-safe HTML.
 */
export function renderDotMarkdown(source: string): string {
  if (!source) return "";
  const blocks: string[] = [];
  const stashBlock = (html: string) => {
    const idx = blocks.length;
    blocks.push(html);
    return `\n\n@@DOTBLK${idx}@@\n\n`;
  };

  let text = source.replace(/\r\n?/g, "\n");

  // 1. Extract fenced code blocks before math/markdown parsing
  text = text.replace(/```([a-zA-Z0-9_+-]*)[ \t]*\n([\s\S]*?)```/g, (_m, lang: string, code: string) => {
    const label = lang ? `<div class="dot-md-code-lang">${escapeHtml(lang)}</div>` : "";
    return stashBlock(
      `<div class="dot-md-code-block">${label}<pre><code>${escapeHtml(code.replace(/\n$/, ""))}</code></pre></div>`,
    );
  });

  // 2. Extract multi-line display math blocks: \[ ... \] and $$ ... $$
  text = text.replace(/\\\[([\s\S]+?)\\\]/g, (_m, expr: string) =>
    stashBlock(`<div class="dot-md-math-block">${renderKatex(expr, true)}</div>`),
  );
  text = text.replace(/\$\$([\s\S]+?)\$\$/g, (_m, expr: string) =>
    stashBlock(`<div class="dot-md-math-block">${renderKatex(expr, true)}</div>`),
  );

  // 3. Parse lines into paragraphs, headings, lists, blockquotes, rules, and tables
  const lines = text.split("\n");
  const out: string[] = [];
  let i = 0;

  while (i < lines.length) {
    const line = lines[i];
    const trimmed = line.trim();

    if (!trimmed) {
      i++;
      continue;
    }

    const blockMarker = /^@@DOTBLK(\d+)@@$/.exec(trimmed);
    if (blockMarker) {
      out.push(blocks[Number(blockMarker[1])] ?? "");
      i++;
      continue;
    }

    // Horizontal rule
    if (/^(-{3,}|\*{3,}|_{3,})$/.test(trimmed)) {
      out.push('<hr class="dot-md-hr" />');
      i++;
      continue;
    }

    // Headings
    const heading = /^(#{1,6})\s+(.+)$/.exec(trimmed);
    if (heading) {
      const level = heading[1].length;
      const clsLevel = Math.min(level, 4);
      out.push(`<h${level} class="dot-md-h${clsLevel}">${renderInline(heading[2])}</h${level}>`);
      i++;
      continue;
    }

    // Markdown table
    if (
      trimmed.includes("|") &&
      i + 1 < lines.length &&
      /^\s*\|?\s*:?-{3,}:?\s*(\|\s*:?-{3,}:?\s*)+\|?\s*$/.test(lines[i + 1])
    ) {
      const tableLines = [lines[i], lines[i + 1]];
      i += 2;
      while (i < lines.length && lines[i].trim().includes("|")) {
        tableLines.push(lines[i]);
        i++;
      }
      out.push(renderTableBlock(tableLines));
      continue;
    }

    // Blockquote
    if (trimmed.startsWith(">")) {
      const quoteLines: string[] = [];
      while (i < lines.length && lines[i].trim().startsWith(">")) {
        quoteLines.push(lines[i].trim().replace(/^>\s?/, ""));
        i++;
      }
      out.push(
        `<blockquote class="dot-md-quote">${quoteLines.map((l) => renderInline(l)).join("<br />")}</blockquote>`,
      );
      continue;
    }

    // Unordered list
    if (/^[-*+]\s+/.test(trimmed)) {
      const items: string[] = [];
      while (i < lines.length && /^[-*+]\s+/.test(lines[i].trim())) {
        items.push(`<li>${renderInline(lines[i].trim().replace(/^[-*+]\s+/, ""))}</li>`);
        i++;
      }
      out.push(`<ul class="dot-md-ul">${items.join("")}</ul>`);
      continue;
    }

    // Ordered list
    if (/^\d+\.\s+/.test(trimmed)) {
      const items: string[] = [];
      while (i < lines.length && /^\d+\.\s+/.test(lines[i].trim())) {
        items.push(`<li>${renderInline(lines[i].trim().replace(/^\d+\.\s+/, ""))}</li>`);
        i++;
      }
      out.push(`<ol class="dot-md-ol">${items.join("")}</ol>`);
      continue;
    }

    // Paragraph (join contiguous plain lines)
    const para: string[] = [];
    while (i < lines.length) {
      const cur = lines[i].trim();
      if (
        !cur ||
        /^@@DOTBLK\d+@@$/.test(cur) ||
        /^(#{1,4})\s+/.test(cur) ||
        /^(-{3,}|\*{3,}|_{3,})$/.test(cur) ||
        cur.startsWith(">") ||
        /^[-*+]\s+/.test(cur) ||
        /^\d+\.\s+/.test(cur)
      ) {
        break;
      }
      para.push(renderInline(lines[i]));
      i++;
    }
    if (para.length) {
      out.push(`<p class="dot-md-p">${para.join("<br />")}</p>`);
    }
  }

  return out.join("\n");
}
