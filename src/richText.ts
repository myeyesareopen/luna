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

type Block =
  | { kind: 'text' | 'code'; text: string }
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

function parseLines(lines: string[], blocks: Block[]) {
  let start = 0;
  let i = 0;
  while (i + 1 < lines.length) {
    const rule = cells(lines[i + 1]);
    const headers = rule?.every((cell) => /^:?-+:?$/.test(cell)) && cells(lines[i]);
    if (!rule || !headers || headers.length !== rule.length) {
      i++;
      continue;
    }

    const before = lines.slice(start, i).join('\n').replace(/\n$/, '');
    if (before) blocks.push({ kind: 'text', text: before });
    const align = rule.map<Alignment>((cell) =>
      cell.endsWith(':') ? (cell.startsWith(':') ? 'center' : 'right') : 'left',
    );
    const rows: string[][] = [];
    i += 2;
    while (i < lines.length) {
      const row = cells(lines[i]);
      if (!row || row.length > headers.length) break;
      rows.push(headers.map((_, column) => row[column] ?? ''));
      i++;
    }
    blocks.push({ kind: 'table', headers, align, rows });
    if (lines[i] === '') i++;
    start = i;
  }
  if (start < lines.length) blocks.push({ kind: 'text', text: lines.slice(start).join('\n') });
}

export function richBlocks(text: string, streaming = false): Block[] {
  const blocks: Block[] = [];
  const chunks = text.replace(/\r\n?/g, '\n').split('```');
  chunks.forEach((chunk, index) => {
    if (index % 2) {
      if (/^luna-chart[ \t]*\n/i.test(chunk)) {
        const chart = chartData(chunk.slice(chunk.indexOf('\n') + 1));
        if (chart) blocks.push({ kind: 'chart', chart });
        else if (streaming && index === chunks.length - 1) blocks.push({ kind: 'pending' });
        else blocks.push({ kind: 'text', text: '图表数据不完整或格式有误，无法绘制。' });
      } else blocks.push({ kind: 'code', text: chunk.replace(/^[\w-]*\n/, '') });
    } else if (chunk) {
      if (/^luna-chart[ \t]*\n/i.test(chunks[index - 1] ?? '')) chunk = chunk.replace(/^\n\n?/, '');
      if (/^luna-chart[ \t]*\n/i.test(chunks[index + 1] ?? '')) chunk = chunk.replace(/\n\n?$/, '');
      if (chunk) parseLines(chunk.split('\n'), blocks);
    }
  });
  return blocks;
}
