// Writes the CourtHand logo SVGs into the folder given as the first argument. Text is set in the
// vendored EB Garamond (fonts/eb-garamond, SIL OFL) and stored as outlines, so the SVGs need no font.
// Needs Node with opentype.js 1.3.4:  node generate.js .  then  node render-png.js .  (Playwright).
const o = require('opentype.js');
const fs = require('fs');
const F = require('path').join(__dirname, '../../fonts/eb-garamond/');
const reg = o.loadSync(F + 'EBGaramond-Regular.otf');
const ita = o.loadSync(F + 'EBGaramond-Italic.otf');
const INK = '#1B2633', PAPER = '#F4EEE1', OX = '#7A2E2A';
const out = process.argv[2];

// Text as a path, centred on cx, baseline y; tracking in em.
function text(font, str, size, cx, y, fill, tracking = 0) {
  const scale = size / font.unitsPerEm;
  let x = 0; const glyphs = font.stringToGlyphs(str); const pos = [];
  glyphs.forEach((g, i) => {
    pos.push(x);
    x += g.advanceWidth * scale + (i < glyphs.length - 1 ? tracking * size : 0);
    if (i < glyphs.length - 1) x += font.getKerningValue(g, glyphs[i + 1]) * scale;
  });
  // measure ink box for exact centring
  let minX = Infinity, maxX = -Infinity, d = '';
  glyphs.forEach((g, i) => {
    const p = g.getPath(pos[i], 0, size); const b = p.getBoundingBox();
    if (b.x1 < b.x2) { minX = Math.min(minX, b.x1); maxX = Math.max(maxX, b.x2); }
  });
  const dx = cx - (minX + maxX) / 2;
  glyphs.forEach((g, i) => { d += g.getPath(pos[i] + dx, y, size).toPathData(2); });
  return { svg: `<path d="${d}" fill="${fill}"/>`, width: maxX - minX };
}
const capH = (font, size) => font.tables.os2.sCapHeight * size / font.unitsPerEm;
const svg = (w, h, body, title) =>
  `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}" role="img" aria-label="${title}"><title>${title}</title>\n${body}\n</svg>\n`;
const lozenge = (cx, cy, r, fill) => `<path d="M${cx} ${cy - r}L${cx + r * 0.62} ${cy}L${cx} ${cy + r}L${cx - r * 0.62} ${cy}Z" fill="${fill}"/>`;
const rule = (x1, x2, y, w, c) => `<line x1="${x1}" y1="${y}" x2="${x2}" y2="${y}" stroke="${c}" stroke-width="${w}"/>`;

// The mark: CH monogram inside a double ring.
function mark(cx, cy, R, fg, bg) {
  const s = R * 1.02; // cap size
  const ch = capH(reg, s);
  const t = text(reg, 'CH', s, cx, cy + ch / 2, fg, -0.02);
  return `<circle cx="${cx}" cy="${cy}" r="${R}" fill="none" stroke="${fg}" stroke-width="${R * 0.035}"/>` +
    `<circle cx="${cx}" cy="${cy}" r="${R * 0.92}" fill="none" stroke="${fg}" stroke-width="${R * 0.012}"/>` + t.svg +
    lozenge(cx, cy - R * 0.70, R * 0.045, fg) + lozenge(cx, cy + R * 0.70, R * 0.045, fg);
}

// Avatar 1024 (dark) and a light variant.
for (const [name, fg, bg] of [['courthand-avatar', PAPER, INK], ['courthand-avatar-light', INK, PAPER]]) {
  const S = 1024;
  fs.writeFileSync(`${out}/${name}.svg`, svg(S, S, `<rect width="${S}" height="${S}" fill="${bg}"/>` + mark(S / 2, S / 2, S * 0.36, fg, bg), 'CourtHand'));
}

// Wordmark block centred at cx: COURTHAND, rule with lozenge, italic tagline.
function wordmark(cx, top, size, tag) {
  const ch = capH(reg, size);
  const w = text(reg, 'COURTHAND', size, cx, top + ch, INK, 0.16);
  const ry = top + ch + size * 0.42, half = w.width * 0.5;
  let b = w.svg + rule(cx - half, cx - size * 0.16, ry, Math.max(1, size * 0.012), INK) +
    rule(cx + size * 0.16, cx + half, ry, Math.max(1, size * 0.012), INK) + lozenge(cx, ry, size * 0.075, OX);
  if (tag) b += text(ita, tag, size * 0.36, cx, ry + size * 0.62, INK, 0.005).svg;
  return b;
}
function frame(w, h, m, gap) {
  return `<rect x="${m}" y="${m}" width="${w - 2 * m}" height="${h - 2 * m}" fill="none" stroke="${INK}" stroke-width="3"/>` +
    `<rect x="${m + gap}" y="${m + gap}" width="${w - 2 * (m + gap)}" height="${h - 2 * (m + gap)}" fill="none" stroke="${INK}" stroke-width="1"/>`;
}
const TAG = 'Filings formatted to the court’s rules and the judge’s own.';

// Banner 1500x500 (X / LinkedIn-style header). Content right of centre to clear the profile photo.
{
  const W = 1500, H = 500;
  fs.writeFileSync(`${out}/courthand-banner.svg`, svg(W, H,
    `<rect width="${W}" height="${H}" fill="${PAPER}"/>` + frame(W, H, 28, 10) + wordmark(W / 2 + 40, 160, 104, TAG), 'CourtHand'));
}
// GitHub social preview 1280x640: mark above the wordmark.
{
  const W = 1280, H = 640;
  fs.writeFileSync(`${out}/courthand-social-card.svg`, svg(W, H,
    `<rect width="${W}" height="${H}" fill="${PAPER}"/>` + frame(W, H, 28, 10) +
    mark(W / 2, 200, 98, INK, PAPER) + wordmark(W / 2, 352, 92, TAG), 'CourtHand'));
}
// README header 1500x360 without the outer frame clutter.
{
  const W = 1600, H = 400;
  fs.writeFileSync(`${out}/courthand-readme.svg`, svg(W, H,
    `<rect width="${W}" height="${H}" fill="${PAPER}"/>` + frame(W, H, 20, 10) + wordmark(W / 2, 110, 104, TAG), 'CourtHand'));
}
