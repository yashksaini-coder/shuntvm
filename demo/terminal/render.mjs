// node render.mjs --check            fixtures match the real REPL, same t => same pixels
// node render.mjs --spot 0,3.9,12    PNGs of single film times into ../out/terminal/spot
// node render.mjs [problem drop ...] full render, 4 browsers, into ../out/terminal/<scene>.mp4
import { chromium } from 'playwright-core';
import { readFileSync, writeFileSync, mkdirSync, rmSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import assert from 'node:assert';

const here = import.meta.dirname, outDir = `${here}/../out/terminal`;
const TL = JSON.parse(readFileSync(`${here}/../timeline.json`));
const args = process.argv.slice(2);

async function open() {
  const browser = await chromium.launch({ executablePath: '/usr/bin/chromium', args: ['--force-color-profile=srgb', '--font-render-hinting=none'] });
  const page = await browser.newPage({ viewport: { width: TL.width, height: TL.height } });
  page.on('pageerror', e => { throw e });
  await page.addInitScript(tl => { window.TL = tl }, TL);
  await page.goto(`file://${here}/index.html`);
  let html, png;
  const shot = async t => {               // seek() returns its markup, so an unchanged frame is not re-shot
    const h = await page.evaluate(t => seek(t), t);
    if (h !== html) { html = h; png = await page.screenshot() }
    return png;
  };
  return { browser, page, shot };
}

if (args[0] === '--check') {
  const { browser, page, shot } = await open();
  const REPL_LINES = await page.evaluate(() => REPL);
  const real = execFileSync('cargo', ['run', '-q'], { cwd: `${here}/../..`, input: Object.keys(REPL_LINES).join('\n') + '\n' }).toString().trimEnd().split('\n');
  assert.deepStrictEqual(Object.values(REPL_LINES), real.slice(1)); // skip the banner: the film shows v0.1.0
  const ts = [0, 3.8, 7.6, 7.85, 10.7, 14, 62.1, 65.1, 67.2, 70.05, 74.9], first = [];
  for (const t of ts) first.push(await shot(t));
  const again = await open();             // fresh browser, reverse order
  for (const i of ts.keys().toArray().reverse()) assert(first[i].equals(await again.shot(ts[i])), `t=${ts[i]} differs`);
  await browser.close(); await again.browser.close();
  console.log('check ok: fixtures match REPL,', ts.length, 'frames pixel-identical');
} else if (args[0] === '--spot') {
  mkdirSync(`${outDir}/spot`, { recursive: true });
  const { browser, shot } = await open();
  for (const t of args[1].split(',')) writeFileSync(`${outDir}/spot/${t.padStart(5, '0')}.png`, await shot(+t));
  await browser.close();
} else {
  const W = 4, workers = await Promise.all(Array.from({ length: W }, open));
  for (const s of TL.scenes.filter(s => s.engine === 'terminal' && (!args.length || args.includes(s.id)))) {
    const n = s.secs * TL.fps, dir = `${outDir}/frames-${s.id}`;
    rmSync(dir, { recursive: true, force: true }); mkdirSync(dir, { recursive: true });
    await Promise.all(workers.map(async ({ shot }, w) => {
      for (let f = Math.floor(n * w / W); f < Math.floor(n * (w + 1) / W); f++)
        writeFileSync(`${dir}/${String(f).padStart(5, '0')}.png`, await shot(s.start + f / TL.fps));
    }));
    execFileSync('ffmpeg', ['-y', '-v', 'error', '-framerate', `${TL.fps}`, '-i', `${dir}/%05d.png`,
      '-vf', 'scale=out_color_matrix=bt709:out_range=tv,format=yuv420p', '-c:v', 'libx264', '-preset', 'slow', '-crf', '12',
      '-colorspace', 'bt709', '-color_primaries', 'bt709', '-color_trc', 'bt709', '-color_range', 'tv',
      '-movflags', '+faststart', `${outDir}/${s.id}.mp4`]);
    rmSync(dir, { recursive: true });
    console.log(s.id, n, 'frames');
  }
  await Promise.all(workers.map(w => w.browser.close()));
}
