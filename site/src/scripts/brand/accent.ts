// Ten accents, the ones of Settings, Appearance: the drawn windows take the one you pick, by the program's own rule.
import { fill } from '../../app/lazy';
import { pair } from '../../data/accents';
import { t } from '../../i18n/t';
import { $, $$ } from '../util';

export function accent() {
  const box = $('#accent'), out = $('output', box);
  $$<HTMLInputElement>('input', box).forEach((i) => i.addEventListener('change', () => {
    out.textContent = i.dataset.name === 'Lime' ? t('Lime, its own') : t(i.dataset.name!);
    $$('.b-bar .win[data-view="tablo"]').forEach(async (win) => {
      try { await fill(win); } catch { return; } // the window may not have come yet
      if (!i.checked) return;
      const { k, ink } = pair(i.value, win.dataset.side === 'dark'), app = $('.app', win);
      for (const [n, v] of [['--k', k], ['--k-ink', ink], ['--green', k], ['--select', k]]) app.style.setProperty(n, v);
    });
  }));
}
