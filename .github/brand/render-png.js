// Renders every SVG in the folder given as the first argument to a PNG of the same size (Playwright Chromium).
const { chromium } = require('playwright'); const fs = require('fs'); const path = require('path');
(async () => {
  const dir = process.argv[2]; const b = await chromium.launch();
  for (const f of fs.readdirSync(dir).filter(f => f.endsWith('.svg'))) {
    const s = fs.readFileSync(path.join(dir, f), 'utf8');
    const [, w, h] = s.match(/width="(\d+)" height="(\d+)"/);
    const scale = Number(process.argv[3] || 1);
    const p = await b.newPage({ viewport: { width: +w, height: +h }, deviceScaleFactor: scale });
    await p.setContent(`<html><body style="margin:0">${s}</body></html>`);
    await p.screenshot({ path: path.join(dir, f.replace('.svg', scale === 1 ? '.png' : `@${scale}x.png`)), omitBackground: false });
    await p.close();
  }
  await b.close();
})();
