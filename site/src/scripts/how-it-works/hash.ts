// A line of text stands for a piece. One other letter, and the hash has nothing in common with the one before.
import { t } from '../../i18n/t';
import { $ } from '../util';
export async function hashLine(root: HTMLElement) {
  if (!crypto?.subtle) return; // only a page served safely may count hashes: without them the box stays away
  const input = $<HTMLInputElement>('input', root), code = $('code', root), said = $('.hash-said', root);
  const count = async (s: string) => [...new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(s)))].map((b) => b.toString(16).padStart(2, '0')).join('');
  const first = await count(input.value), text = input.value; let turn = 0;
  code.textContent = first; root.hidden = false;
  input.addEventListener('input', async () => {
    const mine = ++turn, h = await count(input.value); if (mine !== turn) return;
    code.replaceChildren(); let other = 0;
    for (let i = 0; i < h.length; i++) { const same = h[i] === first[i]; if (!same) other++; const last = code.lastChild; if (same && last?.nodeName === '#text') last.textContent += h[i]; else if (same) code.append(h[i]); else if (last?.nodeName === 'B') last.textContent += h[i]; else { const b = document.createElement('b'); b.textContent = h[i]; code.append(b); } }
    said.textContent = input.value === text ? t('This is its hash, SHA-256.') : t('{n} of the 64 digits are different now. BoltTorrent would throw this piece away.', { n: other });
  });
}
