// Asks GitHub for the latest release and writes what the site says about it: node scripts/release.mjs
// src/data/release.json then holds the version, its date and the name, size and SHA-256 of each file.
import { writeFile } from 'node:fs/promises';

const repo = 'Piwqust/BoltTorrent';
const release = await (await fetch(`https://api.github.com/repos/${repo}/releases/latest`)).json();
if (!release.tag_name) { console.error('GitHub did not answer with a release', release); process.exit(1); }
const files = release.assets
  .filter((a) => /\.(exe|zip|dmg|AppImage|deb|rpm|tar\.gz)$/.test(a.name))
  .map((a) => ({ name: a.name, size: a.size, sha256: a.digest?.replace('sha256:', '') ?? '' }))
  .sort((a, b) => a.name.localeCompare(b.name));
const data = { version: release.tag_name.replace(/^v/, ''), released: release.published_at.slice(0, 10), files };
await writeFile('src/data/release.json', JSON.stringify(data, null, 2) + '\n');
console.log(data.version, data.released, files.length, 'files');
