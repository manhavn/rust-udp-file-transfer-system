import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

const stored = new Map();
globalThis.localStorage = {
  getItem: (key) => stored.get(key) ?? null,
  setItem: (key, value) => stored.set(key, value),
};
globalThis.document = {
  documentElement: { lang: '' },
  querySelector: () => null,
  querySelectorAll: () => [],
};

const i18n = await import('../src/i18n.js');
const rust = await readFile(new URL('../src-tauri/src/lib.rs', import.meta.url), 'utf8');
const frontend = await readFile(new URL('../src/main.js', import.meta.url), 'utf8');

test('English is the default, EN/VI changes persist in the UI', () => {
  assert.equal(i18n.currentLanguage, 'en');
  i18n.setLanguage('vi');
  assert.equal(i18n.currentLanguage, 'vi');
  assert.equal(stored.get('app_language'), 'vi');
  assert.equal(document.documentElement.lang, 'vi');
  i18n.setLanguage('en');
  assert.equal(stored.get('app_language'), 'en');
});

test('native tray provides both sets of labels and the update command', () => {
  for (const label of [
    'Open RTK UDP Transfer', 'Hide to system tray', 'Quit application',
    'Mở RTK UDP Transfer', 'Ẩn xuống khay hệ thống', 'Thoát hoàn toàn',
  ]) {
    assert.ok(rust.includes(label), `Missing native tray label: ${label}`);
  }
  assert.match(rust, /fn set_tray_language\(/);
  assert.match(rust, /set_tray_language,\s*select_file,/);
  assert.match(rust, /tray-language\.txt/);
});

test('native tray updates at startup and on EN/VI click', () => {
  assert.match(frontend, /setLanguage\(currentLanguage\);\s*syncTrayLanguage\(\);/);
  assert.match(frontend, /setLanguage\(button\.dataset\.language\);\s*syncTrayLanguage\(\);/);
  assert.match(frontend, /invoke\("set_tray_language", \{ language \}\)/);
  assert.match(frontend, /invoke\("select_file", \{ language: currentLanguage \}\)/);
});
