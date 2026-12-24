import assert from 'node:assert/strict';
import test from 'node:test';
import { richBlocks } from '../src/richText.ts';

test('Chinese report headings form separate blocks without duplicate blank lines', () => {
  const report = [
    '短期相关性并不稳定。',
    '',
    '## 四、主要影响因素',
    '',
    '### 1. BTC：市场恐慌与杠杆清算',
    '',
    '12月3日、4日分别下跌。',
    '下一行。',
  ].join('\r\n');
  const expected = [
    { kind: 'text', text: '短期相关性并不稳定。' },
    { kind: 'heading', level: 2, text: '四、主要影响因素' },
    { kind: 'heading', level: 3, text: '1. BTC：市场恐慌与杠杆清算' },
    { kind: 'text', text: '12月3日、4日分别下跌。\n下一行。' },
  ];
  assert.deepEqual(richBlocks(report), expected);
  assert.deepEqual(richBlocks(report, true), expected);
});

test('headings support six levels, optional closing hashes and inline markup', () => {
  for (let level = 1; level <= 6; level++) {
    const text = '**行情** [来源](https://example.com/#news) `C#`';
    assert.deepEqual(richBlocks('   ' + '#'.repeat(level) + '\t' + text + ' ##  '), [
      { kind: 'heading', level, text },
    ]);
  }
  assert.deepEqual(richBlocks('##　中文标题\n### C#'), [
    { kind: 'heading', level: 2, text: '中文标题' },
    { kind: 'heading', level: 3, text: 'C#' },
  ]);
});

test('hashes in prose, links, tags, escaped text and fenced code stay literal', () => {
  const plain = [
    '正文 ## 说明',
    '#标签',
    '\\## 这是字面量',
    '    ## 缩进',
    '####### 超过六级',
    '`## 代码`',
    'https://example.com/#anchor',
  ].join('\n');
  assert.deepEqual(richBlocks(plain), [{ kind: 'text', text: plain }]);
  assert.deepEqual(richBlocks('```md\n## 示例\n```\n## 小结'), [
    { kind: 'code', text: '## 示例\n' },
    { kind: 'heading', level: 2, text: '小结' },
  ]);
});

test('tilde fences and longer code fences protect Markdown examples even while streaming', () => {
  const example = '```md\n## 示例\n```\n### 仍是示例\n';
  for (const fence of ['~~~', '````']) {
    const code = fence + 'markdown\n' + example;
    const literal = { kind: 'code', text: example };
    assert.deepEqual(richBlocks(code, true), [literal]);
    assert.deepEqual(richBlocks(code + fence + '\n## 小结'), [
      literal,
      { kind: 'heading', level: 2, text: '小结' },
    ]);
  }
});

test('a heading next to a table or chart is not swallowed as a data row', () => {
  const blocks = richBlocks(
    [
      '## 报价',
      '币种 | 价格',
      '--- | ---',
      'BTC | 100',
      '### BTC | ETH',
      '```luna-chart',
      '{"type":"line","title":"走势","labels":["一","二"],"values":[10,20]}',
      '```',
      '## 来源',
    ].join('\n'),
  );
  assert.deepEqual(
    blocks.map((b) => b.kind),
    ['heading', 'table', 'heading', 'chart', 'heading'],
  );
  assert.deepEqual(blocks[1].rows, [['BTC', '100']]);
  assert.equal(blocks[2].text, 'BTC | ETH');
});

test('a price table keeps linked labels, amounts and column alignment', () => {
  const blocks = richBlocks(
    [
      '**行情**',
      '',
      '| 币种 | 美元价格 | 24小时 | 7天 | 更新时间 |',
      '|---|---:|---:|---:|---:|',
      '| [BTC](https://example.com) | $47,219.78 | +0.34% | +4.85% | 10:49 |',
      '| DOGE | $0.049764 | +0.97% | +11.01% | 10:39 |',
      '',
      '来源：[报价](https://example.com)',
    ].join('\r\n'),
  );
  assert.deepEqual(
    blocks.map((b) => b.kind),
    ['text', 'table', 'text'],
  );
  assert.equal(blocks[0].text, '**行情**');
  assert.equal(blocks[2].text, '来源：[报价](https://example.com)');
  assert.deepEqual(blocks[1].align, ['left', 'right', 'right', 'right', 'right']);
  assert.equal(blocks[1].rows.length, 2);
  assert.deepEqual(blocks[1].rows[0], [
    '[BTC](https://example.com)',
    '$47,219.78',
    '+0.34%',
    '+4.85%',
    '10:49',
  ]);
});

test('optional outer pipes, escaped pipes, inline code and incomplete streamed rows', () => {
  const [table] = richBlocks('名称 | 内容 | 备注\n:--|:-:|--:\na\\|b | `x|y` | **完成**\nc | 12');
  assert.deepEqual(table.align, ['left', 'center', 'right']);
  assert.deepEqual(table.rows, [
    ['a|b', '`x|y`', '**完成**'],
    ['c', '12', ''],
  ]);
});

test('code blocks, plain pipes, and mismatched dividers remain literal', () => {
  const source = '|a|b|\n|---|---|\n|1|2|';
  assert.deepEqual(richBlocks('```md\n' + source + '\n```'), [
    { kind: 'code', text: source + '\n' },
  ]);
  for (const text of ['a | b', 'a | b\n---', 'a | b\n---|---|---', 'a | b\n|---|:']) {
    assert.deepEqual(richBlocks(text), [{ kind: 'text', text }]);
  }
});

test('separate tables do not consume surrounding prose', () => {
  const source = 'a|b\n---|---\n1|2';
  const blocks = richBlocks(source + '\n说明\n' + source);
  assert.deepEqual(
    blocks.map((b) => b.kind),
    ['table', 'text', 'table'],
  );
  assert.equal(blocks[1].text, '说明');
});
