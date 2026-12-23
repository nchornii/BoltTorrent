// Plays one of the program's own animated trophies: const film = await trophy(element, 'first_copy')
import { base } from '../i18n/base';
import lottie, { type AnimationItem } from 'lottie-web/build/player/lottie_light';
const kept = new Map<string, Promise<string>>();
export async function trophy(el: Element, id: string, { loop = true, autoplay = true } = {}): Promise<AnimationItem> {
  if (!kept.has(id)) kept.set(id, (async () => {
    const zip = await (await fetch(`${base}/trophies/${id}.tgs`)).arrayBuffer();
    const stream = new Blob([zip]).stream();
    // some hosts send .tgs already unpacked
    return new Uint8Array(zip)[0] === 0x1f ? new Response(stream.pipeThrough(new DecompressionStream('gzip'))).text() : new Response(stream).text();
  })());
  return lottie.loadAnimation({ container: el, renderer: 'svg', loop, autoplay, animationData: JSON.parse(await kept.get(id)!) });
}
