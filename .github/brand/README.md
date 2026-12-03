# CourtHand logo files

| File | Size | Use it for |
| --- | --- | --- |
| `courthand-avatar.png` / `.svg` | 1024 x 1024 | Profile picture (X, LinkedIn, GitHub). Navy on its own; safe inside a circular crop. |
| `courthand-avatar-light.png` / `.svg` | 1024 x 1024 | The same mark, navy on paper, for light backgrounds. |
| `courthand-banner.png` / `.svg` | 1500 x 500 | Header image on X and similar. The wordmark sits clear of the profile picture. |
| `courthand-social-card.png` / `.svg` | 1280 x 640 | GitHub's social preview (Settings, General, Social preview) and link cards. |
| `courthand-readme.png` / `.svg` | 1600 x 400 | The banner at the top of the front page. |

Upload the PNG to social sites; use the SVG anywhere that takes it (it scales without blurring). The SVGs hold the
letters as outlines, so they need no font installed.

- Typeface: EB Garamond (`fonts/eb-garamond`, SIL Open Font License).
- Colors: ink navy `#1B2633`, paper `#F4EEE1`, oxblood `#7A2E2A` (the small diamond only).
- Tagline: *Filings formatted to the court's rules and the judge's own.*

To redraw them after a change: `node generate.js .` then `node render-png.js .` in this folder (Node with
opentype.js 1.3.4, and Playwright for the PNGs).

Logo © 2026 Gleb Alikhver | Alikhver.com
