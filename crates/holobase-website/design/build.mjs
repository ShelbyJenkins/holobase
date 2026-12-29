// Writes the design to ../target/design/, as the files of its Claude Design canvas.   node build.mjs
//
// Each file in src/ is one artboard: a JSON head, the HTML in the canvas's own template language, and
// sometimes a script, divided by lines of ===. In the HTML, $H2 stands for one of the styles below.
// Without a size in its head, an artboard is 1280 wide and as tall as its content.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { measure } from './measure.mjs';

const SRC = new URL('src/', import.meta.url);
const OUT = new URL('../target/design/', import.meta.url);

const SANS = `'Familjen Grotesk', 'Segoe UI', system-ui, sans-serif`;
const MONO = `'DM Mono', Consolas, monospace`;
const FONTS = `<link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=DM+Mono:wght@400;500&amp;family=Familjen+Grotesk:wght@400;500;700&amp;display=swap">
<style>body{margin:0}</style>`;

const STYLES = {
  ROOT: `container-type: inline-size; background: #EAEEEB; color: #15181A; font-family: ${SANS}; font-size: 17px; line-height: 26px; scroll-margin-top: 60px`,
  IN: `max-width: 1280px; margin: 0 auto; box-sizing: border-box; padding: clamp(44px, 5.2cqi, 66px) clamp(16px, 4.7cqi, 60px); display: flex; flex-direction: column; gap: clamp(24px, 3.2cqi, 40px)`,
  // Two equal halves, or one column where there is no room for two.
  ROW: `display: flex; flex-wrap: wrap; gap: 20px clamp(20px, 6cqi, 76px); align-items: flex-start`,
  L: `flex: 1 1 max(320px, 40%); min-width: 0`,
  R: `flex: 1 1 max(320px, 40%); min-width: 0; display: flex; flex-direction: column; gap: 16px`,
  // The same halves as a grid. BIG stands beside two things, or between them where there is one column.
  GRID: `display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, max(320px, 40%)), 1fr)); grid-auto-flow: dense; gap: clamp(20px, 2.6cqi, 32px) clamp(20px, 6cqi, 76px)`,
  ALL: `grid-column: 1 / -1; min-width: 0`,
  FIRST: `grid-column: 1 / 2; min-width: 0`,
  LAST: `grid-column: -2 / -1; min-width: 0; display: flex; flex-direction: column; gap: 16px`,
  BIG: `grid-row: span 2; align-self: start; min-width: 0`,

  H1: `margin: 0; font-size: clamp(44px, 7.6cqi, 98px); line-height: 1; font-weight: 700; letter-spacing: -0.025em; text-wrap: balance`,
  H2: `margin: 0; font-size: clamp(34px, 4.4cqi, 56px); line-height: 1.02; font-weight: 700; letter-spacing: -0.02em; text-wrap: balance`,
  H3: `margin: 0; font-size: clamp(23px, 2.2cqi, 28px); line-height: 1.12; font-weight: 700; letter-spacing: -0.01em; text-wrap: balance`,
  // The line under a section's title.
  TAG: `margin: clamp(8px, 1cqi, 12px) 0 0; font-size: clamp(20px, 2.1cqi, 26px); line-height: 1.25; font-weight: 500; color: #555D5B; text-wrap: balance`,
  P: `margin: 0; text-wrap: pretty`,
  Q: `margin: 0; color: #555D5B; font-size: 15px; line-height: 22px; text-wrap: pretty`,
  CAP: `margin: 0; font-size: 20px; line-height: 26px; font-weight: 500; text-wrap: pretty`,
  A: `color: #15181A; text-decoration: underline; text-underline-offset: 3px; text-decoration-thickness: 1px`,
  BTN: `appearance: none; border: 0; border-radius: 0; background: #15181A; color: #FFFFFF; font-family: ${SANS}; font-size: 17px; line-height: 22px; font-weight: 500; text-align: left; min-height: 50px; padding: 13px 18px; cursor: pointer; align-self: flex-start`,

  // In the bar, one of the two shows: a phone has no room for "Getting started".
  WIDE: `display: block; overflow: hidden; white-space: nowrap; text-decoration: underline; text-underline-offset: 3px; text-decoration-thickness: 1px; max-width: clamp(0px, (100cqi - 500px) * 999, 9em)`,
  NARROW: `display: block; overflow: hidden; white-space: nowrap; text-decoration: underline; text-underline-offset: 3px; text-decoration-thickness: 1px; max-width: clamp(0px, (500px - 100cqi) * 999, 9em)`,
  // What a bar of the benchmark lies on: 1 time in the middle, 2 and 10 times on both sides, 40 times at the ends.
  TRACK: `display: block; position: relative; height: 16px; margin-top: 5px; background: linear-gradient(#15181A, #15181A) 50% 0 / 1px 100% no-repeat, linear-gradient(#C3CBC7, #C3CBC7) 18.8% 0 / 1px 100% no-repeat, linear-gradient(#C3CBC7, #C3CBC7) 40.6% 0 / 1px 100% no-repeat, linear-gradient(#C3CBC7, #C3CBC7) 59.4% 0 / 1px 100% no-repeat, linear-gradient(#C3CBC7, #C3CBC7) 81.2% 0 / 1px 100% no-repeat`,

  MONO: `font-family: ${MONO}`,
  CODE: `font-family: ${MONO}; font-size: clamp(13px, 1.2cqi, 15px); line-height: 1.6; overflow-wrap: anywhere`,
  PRE: `margin: 0; padding: 14px 12px; background: #FFFFFF; font-family: ${MONO}; font-size: clamp(13px, 1.2cqi, 15px); line-height: 1.6; white-space: pre-wrap; overflow-wrap: anywhere`,

  // The cells of the tables. The first three are the benchmark's.
  CASE: `border-bottom: 1px solid #C3CBC7; vertical-align: top; padding: 6px 8px 6px 0; text-align: left; font-weight: 400; font-size: 15px; line-height: 20px; text-wrap: balance`,
  TIME: `border-bottom: 1px solid #C3CBC7; vertical-align: top; padding: 6px 8px 6px 0; font-family: ${MONO}; font-size: 13px; line-height: 20px`,
  RESULT: `border-bottom: 1px solid #C3CBC7; vertical-align: top; padding: 6px 0; font-size: 14px; line-height: 20px`,
  CELL: `border-bottom: 1px solid #C3CBC7; vertical-align: top; padding: 9px 8px 9px 0; text-align: left; font-weight: 400; line-height: 24px`,
};

// The pages of the canvas, each in rows.
const PAGES = {
  site: [['Main', 'MainRest', 'Phone', 'PhoneMiddle', 'PhoneRest', 'PhoneEnd']],
  pictures: [['SceneAwake', 'SceneAsleep', 'ScenePillow']],
  parts: [['Opening', 'Bytes'], ['Keys', 'ByHand'], ['Question', 'Struct'], ['Versions', 'Server'], ['Ship', 'Which'], ['Benchmark', 'Prompt'], ['Guide', 'Footer']],
};

const NO_SCRIPT = `class Component extends DCLogic {
  renderVals() { return {}; }
}`;

const artboards = {};
for (const file of fs.readdirSync(SRC)) {
  const [head, html, script] = fs.readFileSync(new URL(file, SRC), 'utf8').replaceAll('\r\n', '\n').split(/^===$/m);
  artboards[file.replace('.html', '')] = {
    w: 1280,
    ...JSON.parse(head),
    html: withStyles(html.trim()),
    script: script?.trim() ?? NO_SCRIPT,
    interactive: script !== undefined,
  };
}
assert.deepEqual(Object.values(PAGES).flat(2).sort(), Object.keys(artboards).sort(), 'every artboard has a place');

const everything = Object.values(artboards).map(({ html }) => html).join('');
for (const [link, id] of everything.matchAll(/href="#([^"]*)"/g)) assert(everything.includes(` id="${id}"`), `${link} leads nowhere`);

const heights = measure(artboards, FONTS, [1280, 390]);
for (const [name, artboard] of Object.entries(artboards)) artboard.h ??= heights[name][artboard.w];
// An artboard can be 8000 pixels tall, and the page is taller. So Main and Phone end where the next one goes on.
// Every frame begins with the bar, which is no part of what the next one goes on with.
const rest = (name) => [...artboards[name].html.matchAll(/<dc-import name="(\w+)"/g)].reduce((sum, [, part]) => sum + heights[part][artboards[name].w], 0);
artboards.Main.h -= rest('MainRest');
artboards.Phone.h -= rest('PhoneMiddle') + rest('PhoneRest') + rest('PhoneEnd');

const boards = {};
for (const [page, rows] of Object.entries(PAGES)) {
  let y = 0;
  for (const row of rows) {
    let x = 0;
    for (const name of row) {
      const { title, w, h, interactive } = artboards[name];
      assert(h > 0 && h <= 8000, `${name} is ${h} tall`);
      boards[`${name}.dc.html`] = {
        title, x, y, w, h, page,
        ...(page !== 'pictures' && { expand: 'fill' }),
        ...((page === 'site' || interactive) && { is_interactive: true }),
      };
      x += w + 80;
    }
    y += Math.max(...row.map((name) => artboards[name].h)) + 120;
  }
}

fs.rmSync(OUT, { recursive: true, force: true });
fs.mkdirSync(OUT, { recursive: true });
for (const [name, { title, w, h, html, script }] of Object.entries(artboards)) {
  const sized = html.replace(/<dc-import name="(\w+)"/g, (tag, part) => `${tag} hint-size="100%,${heights[part]?.[w] ?? artboards[part].h}px"`);
  fs.writeFileSync(new URL(`${name}.dc.html`, OUT), `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>${title}</title>
<script src="./support.js"></script>
</head>
<body>
<x-dc>
<helmet>
${FONTS}
</helmet>
${sized}
</x-dc>
<script type="text/x-dc" data-dc-script data-props='{"$preview":{"width":${w},"height":${h}}}'>
${script}
</script>
</body>
</html>
`);
}
fs.writeFileSync(new URL('canvas.json', OUT), JSON.stringify({
  v: 3,
  createdOnFiles: { v: 1, at: '2026-12-26T09:00:00Z' },
  title: 'holobase website',
  launch: { view: 'canvas', page: 'site' },
  pages: [{ id: 'site', name: 'Website' }, { id: 'pictures', name: 'Pictures' }, { id: 'parts', name: 'Parts' }],
  boards,
  order: Object.keys(boards),
  notes: {},
  designSystems: [],
}, null, 1));
console.log(`${Object.keys(boards).length} artboards`);

function withStyles(html) {
  return html
    .replace(/\$([A-Z][A-Z0-9]*)/g, (_, name) => STYLES[name] ?? assert.fail(`there is no style $${name}`))
    // What follows a shared style can change one of its properties. Only the last value stays.
    .replace(/style="([^"]*)"/g, (_, style) => {
      const properties = new Map();
      for (const [, name, value] of style.matchAll(/([\w-]+)\s*:\s*([^;]+)/g)) {
        properties.delete(name);
        properties.set(name, value.trim());
      }
      return `style="${[...properties].map(([name, value]) => `${name}: ${value}`).join('; ')}"`;
    });
}
