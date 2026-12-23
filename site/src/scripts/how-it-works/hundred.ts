// A hundred swarms of each kind, run here and now with the same simulation as on the rack above.
import { num, t } from '../../i18n/t';
import { $ } from '../util';
import { PIECES, trial, type Order } from './sim';

const ALL = 100, KINDS: Order[] = ['rare', 'row'];
export function hundred(root: HTMLElement) {
  const range = $<HTMLInputElement>('input[type=range]', root), out = $('.hu-n', root), copies = $('.hu-copies', root), cursor = $('.hu-cursor', root), again = $<HTMLButtonElement>('.hu-again', root);
  const lanes = KINDS.map((k) => { const e = $(`[data-lane=${k}]`, root); return { k, cells: [...e.querySelectorAll('i')], count: $('.hu-count', e) }; });
  let id = 0, round = 0;
  const place = () => {
    const v = +range.value, k = (v - +range.min) / (+range.max - +range.min);
    cursor.style.left = k * 100 + '%'; out.textContent = String(v); copies.textContent = num(+(v / PIECES).toFixed(2));
    range.setAttribute('aria-valuetext', t('The seed leaves after {n} pieces', { n: v }));
  };
  function go() {
    cancelAnimationFrame(id); place();
    const v = +range.value, sum = [0, 0]; let n = 0;
    const step = () => {
      const t0 = performance.now();
      // as many as fit into one picture; each of them is a whole swarm
      while (n < ALL && performance.now() - t0 < 11) {
        lanes.forEach((l, j) => { const w = trial(1 + n + round * ALL, l.k, v).whole; l.cells[n].className = w ? 'whole' : ''; if (w) sum[j]++; });
        n++;
      }
      lanes.forEach((l, j) => { l.count.textContent = String(sum[j]); for (let k = n; k < ALL; k++) l.cells[k].className = 'wait'; });
      if (n < ALL) id = requestAnimationFrame(step);
    };
    step();
  }
  range.addEventListener('input', go);
  again.addEventListener('click', () => { round++; go(); });
  place();
}
