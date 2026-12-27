// Finds out how tall the artboards are, by laying them out in Edge.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const EDGE = 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe';

// Returns { Opening: { 1280: 1268, 390: 1870 }, .. }, without the artboards that have a height already.
export function measure(artboards, fonts, widths) {
  const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'holobase-design-'));
  const page = path.join(folder, 'page.html');
  const input = JSON.stringify([artboards, widths]).replaceAll('<', '\\u003c');
  fs.writeFileSync(page, `<!doctype html><meta charset="utf-8">${fonts}<body><script>(${layOut})(...${input})</script>`);
  const { stdout } = spawnSync(EDGE, ['--headless=new', `--user-data-dir=${folder}`, '--virtual-time-budget=9000', '--dump-dom', page], { encoding: 'utf8' });
  fs.rmSync(folder, { recursive: true, force: true, maxRetries: 5 });

  const [, report] = /<pre>(.*)<\/pre>/s.exec(stdout) ?? assert.fail('Edge did not finish');
  assert(report.startsWith('{'), report);
  return JSON.parse(report);
}

// Runs in Edge. It knows as much of the canvas's template language as the design uses.
async function layOut(artboards, widths) {
  const valueOf = (expression, values) => {
    const value = expression.split('.').reduce((value, key) => value?.[key], values);
    if (value === undefined) throw new Error(`there is no value for ${expression}`);
    return value;
  };
  const fill = (text, values) => text.replace(/\{\{\s*(.+?)\s*\}\}/g, (_, expression) => valueOf(expression, values));
  const valueIn = (node, attribute, values) => valueOf(node.getAttribute(attribute).replace(/[{}\s]/g, ''), values);

  const fillIn = (parent, values) => {
    for (const node of [...parent.childNodes]) {
      if (node.nodeType === Node.TEXT_NODE) {
        node.data = fill(node.data, values);
      } else if (node.localName === 'dc-import') {
        node.replaceWith(render(node.getAttribute('name')));
      } else if (node.localName === 'sc-if') {
        fillIn(node, values);
        node.replaceWith(...(valueIn(node, 'value', values) ? node.childNodes : []));
      } else if (node.localName === 'sc-for') {
        node.replaceWith(...valueIn(node, 'list', values).flatMap((item) => {
          const copy = node.cloneNode(true);
          fillIn(copy, { ...values, [node.getAttribute('as')]: item });
          return [...copy.childNodes];
        }));
      } else if (node.nodeType === Node.ELEMENT_NODE) {
        for (const attribute of node.attributes) attribute.value = fill(attribute.value, values);
        fillIn(node, values);
      }
    }
  };
  const render = (name) => {
    const template = document.createElement('template');
    template.innerHTML = artboards[name].html;
    const Component = new Function('DCLogic', `${artboards[name].script}\nreturn Component;`)(class {});
    fillIn(template.content, new Component().renderVals());
    return template.content;
  };

  const report = document.createElement('pre');
  try {
    if (!document.fonts.size) throw new Error('the fonts did not load');
    await Promise.all([...document.fonts].map((font) => font.load()));

    const heights = {};
    for (const [name, { h }] of Object.entries(artboards)) {
      if (h) continue;
      heights[name] = {};
      for (const width of widths) {
        const frame = document.createElement('div');
        frame.style.width = `${width}px`;
        frame.append(render(name));
        document.body.replaceChildren(frame);
        if (frame.scrollWidth > width) throw new Error(`${name} does not fit into ${width}`);
        heights[name][width] = frame.scrollHeight;
      }
    }
    report.textContent = JSON.stringify(heights);
  } catch (error) {
    report.textContent = error.stack;
  }
  document.body.replaceChildren(report);
}
