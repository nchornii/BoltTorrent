// Which words the scripts of a page need. A page in another language carries them as JSON in #page-words, and t.ts reads them there.
// It follows the scripts of a page through their imports and takes every string in them that has a translation, so nothing has to be listed.
import { existsSync, readFileSync } from 'node:fs';
import path from 'node:path';
import ts from 'typescript';
import type { Lang } from './langs.ts';
import { type Book, translatePiece } from './page.ts';

type File = { strings: Set<string>; marked: Set<string>; needs: string[] };
const files = new Map<string, File>();
const real = (from: string, to: string) => { const p = path.resolve(path.dirname(from), to); return [p, `${p}.ts`, path.join(p, 'index.ts')].find((x) => /\.(ts|astro)$/.test(x) && existsSync(x)); };

function read(file: string): File {
  const kept = files.get(file); if (kept && !import.meta.env?.DEV) return kept;
  const out: File = { strings: new Set(), marked: new Set(), needs: [] }; files.set(file, out);
  let code = readFileSync(file, 'utf8');
  const need = (spec: string) => { const f = spec.startsWith('.') ? real(file, spec) : undefined; if (f) out.needs.push(f); };
  if (file.endsWith('.astro')) {
    for (const [, spec] of code.matchAll(/^import .*?['"](\.[^'"]+\.astro)['"]/gm)) need(spec);
    code = [...code.matchAll(/<script>([\s\S]*?)<\/script>/g)].map((m) => m[1]).join('\n');
  }
  const visit = (n: ts.Node): void => {
    if (ts.isImportDeclaration(n) || ts.isExportDeclaration(n)) { if (n.moduleSpecifier && ts.isStringLiteral(n.moduleSpecifier)) need(n.moduleSpecifier.text); return; }
    if (ts.isTypeNode(n)) return;
    if (ts.isStringLiteral(n) || ts.isNoSubstitutionTemplateLiteral(n)) { if (/\p{L}/u.test(n.text)) out.strings.add(n.text); }
    // t('…') and w('…'), also t(yes ? '…' : '…')
    if (ts.isCallExpression(n) && ts.isIdentifier(n.expression) && (n.expression.text === 't' || n.expression.text === 'w') && n.arguments[0]) {
      const mark = (a: ts.Expression): void => { if (ts.isStringLiteral(a) || ts.isNoSubstitutionTemplateLiteral(a)) out.marked.add(a.text); else if (ts.isConditionalExpression(a)) { mark(a.whenTrue); mark(a.whenFalse); } else if (ts.isParenthesizedExpression(a)) mark(a.expression); };
      mark(n.arguments[0]);
    }
    ts.forEachChild(n, visit);
  };
  visit(ts.createSourceFile(file, code, ts.ScriptTarget.Latest, true));
  return out;
}
/** Every string in a file and in what it imports: all of them, and those inside t() and w(). */
export function strings(start: string[]) {
  const seen = new Set<string>(), all = new Set<string>(), marked = new Set<string>(), queue = [...start];
  for (let f = queue.pop(); f; f = queue.pop()) { if (seen.has(f)) continue; seen.add(f); const r = read(f); r.strings.forEach((s) => all.add(s)); r.marked.forEach((s) => marked.add(s)); queue.push(...r.needs); }
  return { all, marked, files: seen };
}
/** The words for scripts that start in these files. `missing` hears of those inside t() and w() that have no translation. */
export function wordsFor(start: string[], lang: Lang, book: Book, missing?: (key: string) => void): Book {
  const { all, marked } = strings(start), out: Book = {};
  for (const s of all) { const x = translatePiece(s, lang, book); if (x !== undefined && x !== s) out[s] = x; else if (x === undefined && marked.has(s)) missing?.(s); }
  return out;
}
