// The site may live in a folder of its host: on GitHub Pages it stands at /BoltTorrent/. Pages, data and styles are written as if it stood
// at the root; when everything is built, astro.config.mjs puts the folder into them. Only what a script asks for by itself needs it here.
declare const __BASE__: string;
/** '' or '/BoltTorrent' */
export const folder: string = __BASE__;
/** What a script puts before an address. On the server it is empty: there the finished page gets the folder. */
export const base = typeof document === 'undefined' ? '' : folder;
