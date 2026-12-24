import assert from 'node:assert/strict';
import test from 'node:test';
import { readFileSync } from 'node:fs';
import { richBlocks } from '../src/richText.ts';
import { axisNames, comparison, changeLabel, curve, scale, slices } from '../src/chartGeometry.ts';

const sample = {
  type: 'line',
  title: '销量',
  unit: '件',
  labels: ['北京', '杭州', '深圳'],
  values: [30, 50, 20],
};
const fence = (spec) => '```luna-chart\n' + JSON.stringify(spec) + '\n```';

test('the example in the bundled skill renders without loading external code', () => {
  const text = readFileSync(new URL('../skills/luna-charts/SKILL.md', import.meta.url), 'utf8');
  const charts = richBlocks(text).filter((b) => b.kind === 'chart');
  assert.equal(charts.length, 2);
  assert.deepEqual(charts[0].chart.values, [12, 18, 16]);
  assert.deepEqual(
    charts[1].chart.series.map((row) => row.name),
    ['东店', '西店'],
  );
});

const multi = {
  type: 'line',
  title: '对比',
  unit: 'USD',
  labels: ['03/01', '03/02', '03/03'],
  series: [
    { name: 'BTC', values: [100, 125, 120] },
    { name: 'ETH', values: [10, 8, 11] },
  ],
};

test('one shared timeline works for lines, grouped bars and streamed messages', () => {
  for (const type of ['line', 'bar']) {
    const data = { ...multi, type };
    assert.deepEqual(richBlocks(fence(data))[0].chart, data);
    assert.equal(richBlocks(fence(data).slice(0, -12), true)[0].kind, 'pending');
    assert.deepEqual(richBlocks(fence(data).slice(0, -3), true)[0].chart, data);
  }
});

test('series must have unique names, one unit, one set of dates and complete numeric observations', () => {
  const [a, b] = multi.series;
  for (const other of [
    { ...b, name: ' btc ' },
    { ...b, name: '' },
    { ...b, values: [10, 8] },
    { ...b, values: [10, null, 11] },
    { ...b, values: [10, '8', 11] },
    { ...b, unit: 'CNY' },
    { ...b, labels: multi.labels },
    null,
  ]) {
    assert.equal(richBlocks(fence({ ...multi, series: [a, other] }))[0].kind, 'text');
  }
  for (const change of [
    { type: 'pie' },
    { values: a.values },
    { series: [a] },
    { series: Array.from({ length: 7 }, (_, i) => ({ ...a, name: String(i) })) },
  ]) {
    assert.equal(richBlocks(fence({ ...multi, ...change }))[0].kind, 'text');
  }
});

test('compare moves relative to each first value while keeping the original price data', () => {
  const view = comparison(multi.series, 'USD');
  assert.equal(view.preferChange, true);
  assert.deepEqual(view.changes, [
    [0, 25, 20],
    [0, -20, 10],
  ]);
  assert.equal(changeLabel(view.changes[1][1]), '-20.00%');
  assert.equal(changeLabel(view.changes[0][2]), '+20.00%');
  assert.deepEqual(multi.series[1].values, [10, 8, 11]);
  assert.equal(comparison(multi.series, '%'), undefined);
  for (const values of [
    [0, 12],
    [-2, 0],
    [4, -1],
  ]) {
    assert.equal(comparison([{ values: [12, 15] }, { values }], '件'), undefined);
  }
  assert.equal(comparison([{ values: [10, 12] }, { values: [15, 13] }], '件').preferChange, false);
});

test('three chart kinds and links coexist with normal Markdown and code', () => {
  for (const type of ['line', 'bar', 'pie']) {
    const chart = { ...sample, type };
    const msg = '说明\n\n' + fence(chart) + '\n\n[数据](https://example.com)\n```json\n{}\n```';
    const blocks = richBlocks(msg);
    assert.deepEqual(
      blocks.map((b) => b.kind),
      ['text', 'chart', 'text', 'code'],
    );
    assert.deepEqual(blocks[1].chart, chart);
    assert.ok(blocks[2].text.includes('https://example.com'));
  }
  assert.equal(richBlocks(fence(sample) + '\n' + fence({ ...sample, type: 'bar' })).length, 2);
});

test('streaming only renders complete data and failed charts do not expose raw JSON', () => {
  const start = '```luna-chart\n{"type":"pie","values":[';
  assert.equal(richBlocks(start, true)[0].kind, 'pending');
  assert.equal(richBlocks(start)[0].kind, 'text');
  assert.ok(!richBlocks(start)[0].text.includes('values'));
  assert.equal(richBlocks(fence(sample).slice(0, -3), true)[0].kind, 'chart');
});

test('invalid sizes, numbers, duplicate labels, negative or empty pies are rejected', () => {
  for (const change of [
    { type: 'svg' },
    { type: 'pie', values: [-2, 1, 1] },
    { type: 'pie', values: [0, 0, 0] },
    { labels: ['a', 'a', 'c'] },
    { labels: ['a', 'b', ''] },
    { values: [5, 9] },
    { values: [1, '2', 3] },
    { values: [null, 2, 3] },
    { values: [NaN, 2, 3] },
    { labels: ['a'], values: [1] },
    { labels: Array.from({ length: 91 }, (_, i) => String(i)), values: Array(91).fill(1) },
  ])
    assert.equal(richBlocks(fence({ ...sample, ...change }))[0].kind, 'text');
  const safe = richBlocks(
    fence({ ...sample, externalScript: 'x', href: 'https://example.com' }),
  )[0];
  assert.deepEqual(safe.chart, sample);
});

test('weekly axes fit seven dates, narrow labels preserve the first and last', () => {
  const dates = Array.from({ length: 7 }, (_, i) => '2026-03-1' + i);
  assert.equal(axisNames(dates, 281, false).length, 7);
  const narrow = axisNames(dates, 169, false);
  assert.equal(narrow[0].short, '03/10');
  assert.equal(narrow.at(-1).index, 6);
});

test('bar charts include zero, flat lines and signed axes have positive range', () => {
  for (const values of [
    [0, 0],
    [1, 1],
    [-2, -2],
    [-9, -1],
    [0.001, 0.0015],
    [0.000000003, 0.000000001],
    [-3, 5],
  ]) {
    const bars = scale(values, true);
    assert.ok(bars.low <= 0 && bars.high >= 0);
    for (const a of [bars, scale(values, false)]) {
      assert.ok(a.high > a.low && a.high >= Math.max(...values) && a.low <= Math.min(...values));
      assert.ok(a.ticks.length >= 2 && a.ticks.every(Number.isFinite));
    }
  }
});

test('curves hit samples, pie fractions preserve data and zero slices draw nothing', () => {
  const line = curve([
    { x: 0, y: 5 },
    { x: 3, y: 9 },
    { x: 6, y: 1 },
  ]);
  assert.match(line, /^M0,5 C1,.* 2,9 3,9 C4,9 .* 6,1$/);
  assert.deepEqual(
    slices([30, 50, 20]).map((x) => x.fraction),
    [0.3, 0.5, 0.2],
  );
  const sectors = slices([0, 5]);
  assert.equal(sectors[0].path, '');
  assert.equal(sectors[1].fraction, 1);
  assert.equal((sectors[1].path.match(/A55/g) || []).length, 2);
});
