# sluice — Brand & Logo Guidelines

## 1. The Logo
- **Idea:** **Headgate** is an architectural cross-section of a real sluice gate: a high incoming stream (curved cobalt flow) steps cleanly down beneath a sharp rectilinear sliding gate into a calm, regulated outflow.
- **Versions (`brand/masters/`):**
  - **Primary horizontal:** `sluice-horizontal-color.svg` (light) · `sluice-horizontal-dark.svg` (dark)
  - **Stacked:** `sluice-stacked-color.svg` (light) · `sluice-stacked-dark.svg` (dark)
  - **Symbol-only:** `sluice-symbol-color.svg` · `sluice-symbol-dark.svg` · `sluice-symbol-black.svg` · `sluice-symbol-white.svg` (thinned 1.5 u for dark-ground irradiation)
  - **App icon tile:** `sluice-symbol-tile.svg` (Windows `.ico` / desktop / Start Menu)
  - **Small-size cut (≤ 24 px):** `sluice-symbol-small.svg` (widened 28-unit clearance gap for 16 px tray & favicon)
  - **Wordmark-only:** `sluice-wordmark-black.svg` · `sluice-wordmark-white.svg` (custom outlined paths; never recreate by typing)
- **Exports (`brand/exports/`):** Windows `icon.ico` (`16–256 px`), `128x128.png`, `256x256.png`, web favicon + manifest set, and 1200 px lockup PNGs.

## 2. Clear Space
Keep a minimum clear zone of **1 × `G`** on all sides of the symbol or lockup, where **`G` = the width of the vertical headgate blade** (`44` units on the `256` symbol grid). The clear zone scales proportionally with the logo — never use a fixed pixel margin.

## 3. Minimum Size
| Version | Screen | Print |
|---|---|---|
| Horizontal lockup | 96 px wide | 24 mm wide |
| Stacked lockup | 64 px wide | 18 mm wide |
| Symbol (standard) | 24 px | 8 mm |
| Symbol (small cut) | 16 px (`sluice-symbol-small.svg` / `icon.ico`) | 6 mm |

## 4. Colour Palette

### Primary (Logo & Core UI)
| Name | HEX | RGB | CMYK (approx.) | Pantone (approx.) | Use |
|---|---|---|---|---|---|
| Sluice Cobalt | `#1D5FBF` | `29, 95, 191` | `85, 50, 0, 25` | `2727 C` | Flow mark on light surfaces (6.1 : 1 vs white) |
| Signal Blue | `#4A90D9` | `74, 144, 217` | `66, 34, 0, 15` | `279 C` | Flow mark on dark surfaces & app tile (5.6 : 1 vs Obsidian) |
| Obsidian Ink | `#121316` | `18, 19, 22` | `75, 68, 60, 88` | `Black 6 C` | Headgate, wordmark, one-colour mark, dark tile (`#111215`) |
| Titanium | `#F4F4F5` | `244, 244, 245` | `0, 0, 0, 4` | `Cool Gray 1 C` | Headgate & wordmark on dark surfaces (17.0 : 1 vs Obsidian) |

### Secondary (UI Telemetry Accents — ≤ 10–15% of layout)
| Name | HEX (Dark / Light) | Use |
|---|---|---|
| Regulator Amber | `#D9913B` / `#B8660A` | Upload telemetry, active cap/limit states |
| Clear Emerald | `#5FC39C` / `#0C3D22` | Healthy / connected service status |
| Canvas Light | `#F1F2F4` / `#FFFFFF` | Light surfaces & documentation |

*(Pantone and CMYK equivalents are approximations — proof against physical swatch books before offset print.)*

**Approved background pairings:**
- Light (`#FFFFFF`, `#F1F2F4`): Full-colour Cobalt + Obsidian (`*-color.svg`) or one-colour Obsidian (`*-black.svg`).
- Dark (`#0E0E10`, `#111215`, `#141416`): Full-colour Signal Blue + Titanium (`*-dark.svg`) or reversed white (`*-white.svg`).
- Busy desktops / photos: Use the enclosed Obsidian app tile (`sluice-symbol-tile.svg`).

## 5. Typography
- **Wordmark:** Custom geometric lowercase paths (`sluice`), matching the symbol's circular bend radius and rectilinear terminals. Never replace with live typed text.
- **UI & Docs:** System neo-grotesque (`Segoe UI Variable` / `Inter`) for headings & body; tabular monospace (`Cascadia Mono` / `JetBrains Mono` with `tnum`) for live throughput readouts and CLI output.

## 6. Do's & Don'ts
- **Do** use the dedicated `-dark` variant on dark surfaces and `-white` (irradiated-thinned) when monochrome white is required.
- **Do** use `sluice-symbol-small.svg` or the bundled multi-size `icon.ico` at 16–24 px.
- **Don't** stretch, rotate, or recolour the flow and gate outside the approved palette.
- **Don't** add drop shadows, outer glows, gradients, or strokes to the flat master paths.
- **Don't** rearrange the symbol/wordmark proportions or recreate `sluice` by typing it in a stock font.

## 7. Production Notes
- All master SVGs are pure filled paths (`0` live `<text>`, `0` filters, `0` masks, `100/100` `svg_audit.py` score).
- Before commercial trademark registration, run an official trademark clearance and reverse-image search in your target jurisdictions.
