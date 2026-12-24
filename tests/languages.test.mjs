import assert from 'node:assert/strict';
import test from 'node:test';
import { readFileSync } from 'node:fs';

const read = (path) => readFileSync(new URL('../' + path, import.meta.url), 'utf8');
const catalog = JSON.parse(read('src/messages.json'));
const codes = ['en', 'ja', 'ko', 'fr', 'de', 'es', 'pt', 'zh'];

test('translations preserve placeholders and cover the UI in every language', () => {
  for (const [source, translations] of Object.entries(catalog)) {
    assert.equal(translations.length, codes.length - 1, source);
    for (const text of translations) {
      assert.ok(text.trim().length, source);
      assert.deepEqual(text.match(/\{\d+\}/g), source.match(/\{\d+\}/g), source);
    }
  }
  for (const name of ['App', 'SpeechStage', 'ChartView', 'Rich']) {
    const source = read('src/' + name + '.svelte');
    for (const [, key] of source.matchAll(/\btr\(\s*'([^']+)'/g)) assert.ok(catalog[key], key);
  }
  for (const [, key] of read('src/api.ts').matchAll(/\w+: '([\p{Script=Han}]+)'/gu))
    assert.ok(catalog[key], key);
});

test('native, desktop, and setup languages agree', () => {
  const ui = read('src/i18n.svelte.ts');
  const native = read('src-tauri/src/preferences.rs');
  const setup = read('src-tauri/installer/options.nsh');
  const { nsis } = JSON.parse(read('src-tauri/tauri.installer.conf.json')).bundle.windows;
  assert.equal(nsis.languages.length, codes.length);
  assert.ok(nsis.displayLanguageSelector);
  assert.ok(native.includes(JSON.stringify(codes).replaceAll(',', ', ')));
  assert.deepEqual(
    [...ui.matchAll(/^  ([a-z]{2}): '/gm)].map((m) => m[1]),
    codes,
  );
  for (const code of codes) assert.ok(setup.includes('"' + code + '"'), code);
  for (const key of ['Software\\Luna\\Preferences', '"Language"', '"Workspace"']) {
    assert.ok(native.includes(key) && setup.includes(key), key);
  }
});
