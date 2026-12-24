import assert from 'node:assert/strict';
import test from 'node:test';
import { richBlocks } from '../src/richText.ts';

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
