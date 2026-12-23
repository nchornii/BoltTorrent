// The translations: English key → words. How the keys are made is told in page.ts.
import type { Lang } from './langs';
import type { Book } from './page';
import ru from './ru.json';
import pt from './pt.json';
import zh from './zh.json';
import hu from './hu.json';
export const books: Record<Exclude<Lang, 'en'>, Book> = { ru, pt, zh, hu };
