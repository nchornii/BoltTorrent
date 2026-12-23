// The words of the finder (src/data/find.ts) in each language. core.ts asks for them when the finder is first opened.
import type { APIRoute } from 'astro';
import path from 'node:path';
import { books } from '../../i18n/books';
import type { Lang } from '../../i18n/langs';
import { wordsFor } from '../../i18n/words';

type Other = Exclude<Lang, 'en'>;
export const getStaticPaths = () => Object.keys(books).map((lang) => ({ params: { lang } }));
export const GET: APIRoute = ({ params }) => new Response(JSON.stringify(wordsFor([path.resolve('src/data/find.ts')], params.lang as Other, books[params.lang as Other])), { headers: { 'content-type': 'application/json' } });
