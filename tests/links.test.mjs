import assert from 'node:assert/strict';
import test from 'node:test';
import { inlineParts } from '../src/richText.ts';

test('a PowerPoint download appears as one labeled link, even across a soft wrap', () => {
  const title = '下载《Luna 沟通与任务执行规范》';
  const file = 'C:/Users/Example/Documents/Codex/Projects/assistant/Luna-沟通与任务执行规范.pptx';
  for (const gap of ['', '\n', '  \n  ']) {
    const text = '已完成 7 页可编辑的 PowerPoint。[' + title + ']' + gap + '(<' + file + '>)。';
    assert.deepEqual(inlineParts(text), [
      { kind: 'text', text: '已完成 7 页可编辑的 PowerPoint。' },
      { kind: 'file', text: title, href: file.replaceAll('/', '\\') },
      { kind: 'text', text: '。' },
    ]);
  }
});

test('paths support drive letters, backslashes, parentheses, file URLs and encoded names', () => {
  for (const target of [
    'D:\\My Files\\汇报 (2).pptx',
    '/D:/My%20Files/%E6%B1%87%E6%8A%A5%20(2).pptx',
    'file:///D:/My%20Files/汇报%20%282%29.pptx',
    '<D:/My Files/汇报 (2).pptx>',
  ]) {
    assert.deepEqual(inlineParts('[查看](' + target + ')'), [
      { kind: 'file', text: '查看', href: 'D:\\My Files\\汇报 (2).pptx' },
    ]);
  }
  assert.equal(
    inlineParts('[报告](<C:/图表/增长 50% (含 (税)).pdf>)')[0].href,
    'C:\\图表\\增长 50% (含 (税)).pdf',
  );
});

test('ordinary web links and inline code coexist with local links', () => {
  const parts = inlineParts(
    '`[示例](C:/demo.pdf)` [网页](https://example.com/a_(b)) [文件](C:/a.pdf) https://example.com',
  );
  assert.deepEqual(
    parts.map((p) => p.kind),
    ['code', 'text', 'link', 'text', 'file', 'text', 'link'],
  );
  assert.equal(parts[2].href, 'https://example.com/a_(b)');
  assert.equal(parts[6].href, 'https://example.com');
  assert.deepEqual(inlineParts('**[下载](<C:/文件.pptx>)**'), [
    { kind: 'bold', text: '[下载](<C:/文件.pptx>)' },
  ]);
});

test('unfinished, unsupported, network and traversal links do not become buttons', () => {
  for (const path of [
    'file://server/path',
    'javascript:alert(1)',
    'data:text/plain,value',
    '//host/file',
    '\\\\host\\share\\a.pdf',
    'relative.txt',
    'D:relative',
    'D:/../a.pdf',
    'D:/%2E%2E/a.pdf',
    'D:/file:extra.pdf',
    'D:/name%00.pdf',
  ]) {
    const raw = '[查看](' + path + ')';
    assert.deepEqual(inlineParts(raw), [{ kind: 'text', text: raw }], path);
  }
  const pending = '[查看](<C:/Document Files/报告.pptx>';
  assert.deepEqual(inlineParts(pending), [{ kind: 'text', text: pending }]);
});
