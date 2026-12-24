import messages from './messages.json';

// Same order as preferences::LANGS. The last column uses the source text.
export const languages = {
  en: 'English',
  ja: '日本語',
  ko: '한국어',
  fr: 'Français',
  de: 'Deutsch',
  es: 'Español',
  pt: 'Português (Brasil)',
  zh: '简体中文',
};
type Locale = keyof typeof languages;
export type Preferences = { language: 'auto' | Locale; locale: Locale; workspace: string };
export const ui = $state<Preferences>({ language: 'auto', locale: 'zh', workspace: '' });
const catalog: Record<string, string[]> = messages;
const codes = Object.keys(languages);
export function tr(key: string, value?: string): string {
  const format = Object.hasOwn(catalog, key)
    ? (catalog[key][codes.indexOf(ui.locale)] ?? key)
    : key;
  return value == null ? format : format.replace('{0}', () => value);
}
export function localNotice(text: string) {
  return text
    .split('\n')
    .map((line) => {
      const progress = /^已读 (\d+) 轮，正在核对项目文件、日志和进程$/.exec(line);
      return progress ? tr('已读 {0} 轮，正在核对项目文件、日志和进程', progress[1]) : tr(line);
    })
    .join('\n');
}
// Only translate Luna's own label. The exact command, paths and approval reason are evidence.
export function approvalText(text: string) {
  const [label, ...details] = text.split('\n');
  return [tr(label), ...details].join('\n');
}
export function applyLanguage(prefs?: Preferences) {
  if (!prefs) return;
  Object.assign(ui, prefs);
  document.documentElement.lang =
    ui.locale === 'zh' ? 'zh-CN' : ui.locale === 'pt' ? 'pt-BR' : ui.locale;
}
