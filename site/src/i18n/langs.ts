// The languages of the site. English is the source and stands at /, the others at /ru/, /pt/, /zh/ and /hu/.
export const langs = {
  en: { tag: 'en', name: 'English', og: 'en_GB' },
  ru: { tag: 'ru', name: 'Русский', og: 'ru_RU' },
  pt: { tag: 'pt-BR', name: 'Português', og: 'pt_BR' },
  zh: { tag: 'zh-Hans', name: '简体中文', og: 'zh_CN' },
  hu: { tag: 'hu', name: 'Magyar', og: 'hu_HU' },
} as const;
export type Lang = keyof typeof langs;
export const isLang = (x: string | undefined): x is Lang => !!x && x in langs;
/** /help/ in a language: /ru/help/ */
export const inLang = (path: string, lang: Lang) => (lang !== 'en' ? `/${lang}${path}` : path === '/404/' ? '/404.html' : path);
