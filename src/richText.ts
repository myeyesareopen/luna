type Alignment = 'left' | 'center' | 'right';
type Block =
  | { kind: 'text' | 'code'; text: string }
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

export function richBlocks(text: string): Block[] {
  const blocks: Block[] = [];
  const chunks = text.replace(/\r\n?/g, '\n').split('```');
  chunks.forEach((chunk, index) => {
    if (index % 2) blocks.push({ kind: 'code', text: chunk.replace(/^[\w-]*\n/, '') });
    else if (chunk) parseLines(chunk.split('\n'), blocks);
  });
  return blocks;
}
