type Alignment = 'left' | 'center' | 'right';
export type Series = { name: string; values: number[] };
export type Chart = {
  title: string;
  unit: string;
  labels: string[];
} & (
  | { type: 'line' | 'bar' | 'pie'; values: number[]; series?: never }
  | { type: 'line' | 'bar'; series: Series[]; values?: never }
);

function validValues(values: unknown, length: number): values is number[] {
  return (
    Array.isArray(values) &&
    values.length === length &&
    values.every(
      (n) => Number.isFinite(n) && Math.abs(n) <= 1e100 && (n === 0 || Math.abs(n) >= 1e-100),
    )
  );
}

// Keep saved and streamed replies declarative. Only pass known, bounded data to SVG.
function chartData(source: string): Chart | undefined {
  if (source.length > 16384) return;
  try {
    const { type, title, labels, values, series, unit = '' } = JSON.parse(source);
    if (type !== 'line' && type !== 'bar' && type !== 'pie') return;
    if (
      typeof title !== 'string' ||
      !title.trim() ||
      title.length > 100 ||
      typeof unit !== 'string' ||
      unit.length > 20
    )
      return;
    if (
      !Array.isArray(labels) ||
      labels.length < (type === 'line' ? 2 : 1) ||
      labels.length > (type === 'line' ? 90 : type === 'bar' ? 30 : 10) ||
      !labels.every((v) => typeof v === 'string' && v.trim() && v.length <= 80)
    )
      return;
    const names = labels.map((v) => v.trim());
    if (new Set(names).size !== names.length) return;
    const common = { title: title.trim(), unit: unit.trim(), labels: names };
    if (series !== undefined) {
      if (
        type === 'pie' ||
        values !== undefined ||
        !Array.isArray(series) ||
        series.length < 2 ||
        series.length > 6
      )
        return;
      const seen = new Set<string>();
      const rows: Series[] = [];
      for (const row of series) {
        if (typeof row?.name !== 'string' || !validValues(row.values, names.length)) return;
        const name = row.name.trim();
        if (
          !name ||
          name.length > 40 ||
          seen.has(name.toLowerCase()) ||
          (row.unit !== undefined && row.unit !== common.unit) ||
          row.labels !== undefined
        )
          return;
        seen.add(name.toLowerCase());
        rows.push({ name, values: row.values });
      }
      return { ...common, type, series: rows };
    }
    if (!validValues(values, names.length)) return;
    if (type === 'pie' && (values.some((n) => n < 0) || !values.some((n) => n > 0))) return;
    return { ...common, type, values };
  } catch {
    return;
  }
}

type InlinePart =
  | { kind: 'text' | 'code' | 'bold'; text: string }
  | { kind: 'link' | 'file'; text: string; href: string };

// Codex uses drive paths, /C:/... and file:///C:/... in Markdown destinations.
// Decode only the destination, never the displayed label or surrounding message.
function filePath(target: string): string | undefined {
  const match = /^(?:file:\/\/\/|\/)?([a-z]:[\\/].*)$/i.exec(target);
  if (!match) return;
  let path = match[1];
  try {
    path = decodeURIComponent(path);
  } catch {
    // A literal % in a Windows file name isn't necessarily a URI escape.
  }
  path = path.replaceAll('/', '\\');
  if (
    /[<>:"|?*]/.test(path.slice(2)) ||
    path.split('\\').includes('..') ||
    [...path].some((c) => c.charCodeAt(0) < 32)
  )
    return;
  return path;
}

export function inlineParts(line: string): InlinePart[] {
  // Code and emphasis take precedence over links. Angle brackets delimit paths
  // with spaces or parentheses. Also accept a soft wrap after the link label.
  const tokens =
    /`[^`\n]+`|\*\*[^*]+\*\*|\[([^\[\]\n]+)\][ \t]*(?:\n[ \t]*)?\((?:[ \t]*<([^<>\n]+)>[ \t]*|((?:[^<>()\n]|\([^()\n]*\))+))\)|https?:\/\/[^\s，。！？）)\]<>`]+/gi;
  const parts: InlinePart[] = [];
  let start = 0;
  for (const match of line.matchAll(tokens)) {
    const [raw, label, wrapped, bare] = match;
    if (match.index > start) parts.push({ kind: 'text', text: line.slice(start, match.index) });
    start = match.index + raw.length;
    if (raw.startsWith('`')) parts.push({ kind: 'code', text: raw.slice(1, -1) });
    else if (raw.startsWith('**')) parts.push({ kind: 'bold', text: raw.slice(2, -2) });
    else {
      const href = (wrapped ?? bare ?? raw).trim();
      const text = label ?? raw;
      if (/^https?:\/\/\S+$/i.test(href)) parts.push({ kind: 'link', text, href });
      else {
        const path = filePath(href);
        parts.push(path ? { kind: 'file', text, href: path } : { kind: 'text', text: raw });
      }
    }
  }
  if (start < line.length) parts.push({ kind: 'text', text: line.slice(start) });
  return parts;
}

type Block =
  | { kind: 'text' | 'code'; text: string }
  | { kind: 'heading'; level: number; text: string }
  | { kind: 'chart'; chart: Chart }
  | { kind: 'pending' }
  | { kind: 'table'; headers: string[]; align: Alignment[]; rows: string[][] };

// Only unescaped pipes outside inline code separate cells. Outer pipes are optional.
function cells(line: string): string[] | undefined {
  if (!line.includes('|')) return;
  const result = [''];
  for (const token of line.trim().split(/(\\[\\|]|`[^`]*`|\|)/g)) {
    if (token === '|') result.push('');
    else result[result.length - 1] += token === '\\|' ? '|' : token;
  }
  if (result.length === 1) return;
  if (!result[0]) result.shift();
  if (!result.at(-1)) result.pop();
  if (result.length) return result.map((cell) => cell.trim());
}

// ATX headings also accept the full-width space common in Chinese text.
const headingStart = /^ {0,3}(#{1,6})(?=[ \t\u3000]|$)/;
const fenceEnd = /^ {0,3}(`{3,}|~{3,})[ \t]*$/;

function openingFence(line: string) {
  const match = /^ {0,3}(`{3,}|~{3,})(.*)$/.exec(line);
  if (!match || (match[1].startsWith('`') && match[2].includes('`'))) return;
  return { marker: match[1], info: match[2] };
}

function fencedBlock(info: string, text: string, pending: boolean): Block {
  if (info.trim().toLowerCase() !== 'luna-chart') return { kind: 'code', text };
  const chart = chartData(text);
  if (chart) return { kind: 'chart', chart };
  if (pending) return { kind: 'pending' };
  return { kind: 'text', text: '图表数据不完整或格式有误，无法绘制。' };
}

export function richBlocks(text: string, streaming = false): Block[] {
  const lines = text.split(/\r\n?|\n/);
  const blocks: Block[] = [];
  const prose: string[] = [];
  function flush() {
    // Block margins own the gap. Keep line breaks within the surrounding prose.
    while (prose.length && !prose.at(-1)?.trim()) prose.pop();
    if (prose.length) blocks.push({ kind: 'text', text: prose.join('\n') });
    prose.length = 0;
  }

  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    const fence = openingFence(line);
    if (fence) {
      flush();
      // Shorter fences in a Markdown example belong to the example itself.
      const start = ++i;
      while (i < lines.length && !fenceEnd.exec(lines[i])?.[1].startsWith(fence.marker)) i++;
      const closed = i < lines.length;
      const body = lines.slice(start, i).join('\n') + (closed && start < i ? '\n' : '');
      blocks.push(fencedBlock(fence.info, body, streaming && !closed));
      i++;
      continue;
    }

    const heading = headingStart.exec(line);
    if (heading) {
      flush();
      const title = line
        .slice(heading[0].length)
        .trimEnd()
        .replace(/[ \t\u3000]#+$/, '')
        .trim();
      if (title) blocks.push({ kind: 'heading', level: heading[1].length, text: title });
      i++;
      continue;
    }

    const rule = i + 1 < lines.length ? cells(lines[i + 1]) : undefined;
    const headers = rule?.every((cell) => /^:?-+:?$/.test(cell)) && cells(line);
    if (!rule || !headers || headers.length !== rule.length) {
      if (prose.length || line.trim()) prose.push(line);
      i++;
      continue;
    }

    flush();
    const align = rule.map<Alignment>((cell) =>
      cell.endsWith(':') ? (cell.startsWith(':') ? 'center' : 'right') : 'left',
    );
    const rows: string[][] = [];
    i += 2;
    while (i < lines.length && !headingStart.test(lines[i]) && !openingFence(lines[i])) {
      const row = cells(lines[i]);
      if (!row || row.length > headers.length) break;
      rows.push(headers.map((_, column) => row[column] ?? ''));
      i++;
    }
    blocks.push({ kind: 'table', headers, align, rows });
  }
  flush();
  return blocks;
}
