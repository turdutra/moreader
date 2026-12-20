# moreader brand

The identity of moreader, a self-hosted library for ebooks, audiobooks and comics. It comes from
the logo: an open book shaped like a heart, with calligraphic curls at the bottom corners.
Raspberry cover, ivory pages, blush page lines.

**Character:** warm, bookish, friendly, calm. A quiet reading room with one bright colour, not a
dashboard. Surfaces are ivory and warm greys, never cold blue-greys; raspberry is used sparingly, for
the things you can act on.

Files in this folder:

| File | What |
| --- | --- |
| `BRAND.md` | this document |
| `index.html` | the same identity as a small page to look at (open it in a browser) |
| `tokens.json` | the colours, source of truth for the script, the CSS and the tests |
| `contrast.py` | computes the WCAG contrast of every pair; `--check` fails below the minimum, `--update` rewrites the generated tables below |
| `make_page.py` | regenerates `index.html` from `tokens.json` |
| `logo-transparent.png` | the logo, transparent outside the heart (use this one) |
| `logo-square.png` | the logo on ivory, square |
| `logo-original*.png` | the files as delivered (flat colour `#D20D52` on the non-transparent one) |

The web client has the same assets in `web/static`: `logo.png` (128 px), `favicon-32.png`,
`favicon-64.png`, `apple-touch-icon.png`, `icon-192.png`, `icon-512.png`, `icon-maskable-512.png`.

## Logo

**Measured colours** (median of the opaque pixels of `logo-transparent.png`): raspberry `#CF034C`
(the flat original is `#D20D52`), ivory `#FEF8EF`, blush `#FBA1AA`. The palette below uses these
exact values, so the logo and the interface match.

### Clear space

Keep a margin of **¼ of the logo's height** (about the size of one curl) free on every side. No text,
edges or other images inside it. The one exception is the header, where the wordmark sits to the
right at a gap of 8 px.

### Sizes

| Size | Use | Source file |
| --- | --- | --- |
| 16 px | browser tab only, as the favicon | `favicon-32.png` (the browser scales it) |
| 24 px | smallest size anywhere in the interface (dense lists, inline marks) | `logo.png` |
| 30 px | the app header, next to the wordmark | `logo.png` |
| 32 and 64 px | favicons, browser UI | `favicon-32.png`, `favicon-64.png` |
| 180 px | iOS home screen | `apple-touch-icon.png` |
| 192 and 512 px | install icons, store listings | `icon-192.png`, `icon-512.png` |
| 512 px, maskable | Android adaptive icon (logo inside the 80% safe zone) | `icon-maskable-512.png` |

Below 24 px the page lines and the spine details turn to mush: do not use the full logo there, use the
favicon file or no logo. Never scale a raster up: `logo.png` is 128 px, good for 32 px at 4x density.
For larger display use take `logo-transparent.png` (994 px).

### Backgrounds

| Background | What to do | Contrast of the raspberry mark |
| --- | --- | --- |
| Ivory or white (`bg`, `surface`) | the logo as is | 5.3:1 |
| Dark (`bg`, `surface` of the dark theme) | the logo as is: the ivory pages stay ivory, the raspberry outline is a graphic with at least 3:1 | 3.1 to 3.4:1 |
| Dark raised surfaces (`surface-raised`), photos, anything busy | put the logo on its **plate**: a rounded square (radius 22%) filled `ivory-100`, as in `icon-*.png`. The raspberry outline is only 2.8:1 on `surface-raised` | 5.3:1 on the plate |
| Raspberry | the logo disappears. Use the plate, or leave the logo out | n/a |

A one-colour ivory version of the mark for raspberry backgrounds does not exist yet; ask for one if a
raspberry splash or banner is needed.

### Wordmark

"moreader", lower case, set in **Young Serif** at normal letter spacing, colour `text` (not
raspberry: the logo already carries the colour). In the header it is 22 px (1.375 rem). It is live
text, there is no wordmark image.

### Don'ts

- Do not recolour the logo, add gradients, outlines or shadows, or put it on a gradient.
- Do not stretch, rotate, crop the curls, or redraw the book.
- Do not put it on raspberry, on blush-pink or on photos without the plate.
- Do not rebuild the wordmark in another font, in capitals, or in raspberry.
- Do not use the logo as a bullet, a loading spinner or a rating symbol.
- Do not use it smaller than 24 px except as the favicon.

## Palette

### Brand colours

| Name | Hex | Role |
| --- | --- | --- |
| **Raspberry 600** | `#CF034C` | the logo; accent in the light theme; theme colour of the browser and the PWA |
| Raspberry 700 | `#A80240` | accent hover, links in the paper reader theme |
| Raspberry 800 | `#82022F` | pressed state, strong emphasis |
| Raspberry 900 | `#5C0121` | deepest tint, rarely used |
| Raspberry 400 | `#FF6A95` | accent in the dark theme |
| Raspberry 300 | `#FF8FB0` | accent hover and focus ring in the dark theme, link in the night reader theme |
| Raspberry 100 | `#FFDCE6` | soft fills |
| Raspberry 50 | `#FFF0F4` | softest fill |
| **Blush 300** | `#FBA1AA` | the page lines of the logo; illustrations, empty states. Decorative: never text |
| Blush 100 | `#FDDDE0` | soft fills |
| **Ivory 100** | `#FEF8EF` | the pages of the logo; page background of the light theme; background colour of the PWA |
| Ivory 50 | `#FFFDFA` | card surface in the light theme |
| Ivory 200 | `#F8EEE0` | hover fills on ivory |
| Ivory 300 | `#EBDFD2` | borders on ivory |

### Ink (the neutrals)

Warm greys: hue about 8° (a red-brown that sits between the raspberry and the ivory), low saturation.
Never use a blue-grey next to this palette.

| Name | Hex | Used for |
| --- | --- | --- |
| Ink 950 | `#120D0C` | near-black |
| Ink 900 | `#211817` | text in the light theme |
| Ink 850 | `#2C2220` | |
| Ink 800 | `#382B29` | |
| Ink 700 | `#50413F` | |
| Ink 600 | `#6B5A57` | muted text in the light theme |
| Ink 500 | `#877673` | strong borders in the light theme, "other" in charts |
| Ink 400 | `#AB9E9C` | disabled, decorative |
| Ink 300 | `#D1C9C7` | |
| Ink 200 | `#E8E3E3` | |
| Ink 100 | `#F3F0EF` | |

The dark theme backgrounds (`#171112`, `#211819`, `#2C2123`) are Ink 950 to 850 with a trace more
raspberry in them, so that raspberry and ivory sit on them without a colour clash.

## Semantic tokens

Components never use a palette name or a hex value; they use these CSS custom properties
(`web/src/styles/tokens.css`). The names are the ones the web client already used (`--bg`, `--muted`,
`--ok`, `--accent-text`), so older code keeps working; new ones were added next to them.

Light is the default. **Dark** applies when the system asks for it, or when the user picks it in
Settings. Danger (`#B42318`, a red that leans orange) is kept apart from the raspberry accent; it is
never the only signal, errors always have text or an icon as well.

<!-- tokens:start -->
| Token (`--name`) | Light | Dark | Use |
| --- | --- | --- | --- |
| `bg` | `#FEF8EF` | `#171112` | page background |
| `surface` | `#FFFDFA` | `#211819` | cards, header, inputs |
| `surface-raised` | `#FFFFFF` | `#2C2123` | menus, popovers, dialogs |
| `text` | `#211817` | `#F6EDE7` | body text, headings |
| `muted` | `#6B5A57` | `#B9A9AB` | secondary text, hints, placeholders |
| `border` | `#EBDFD2` | `#3A2E31` | dividers, card outlines (decorative) |
| `border-strong` | `#877673` | `#8A7A7D` | input and control outlines (needed to find the control) |
| `accent` | `#CF034C` | `#FF6A95` | links, primary buttons, active nav, selected state |
| `accent-hover` | `#A80240` | `#FF8FB0` | hover and pressed state of accent |
| `accent-text` | `#FFFFFF` | `#2B0612` | text and icons on an accent fill |
| `focus` | `#CF034C` | `#FF8FB0` | keyboard focus ring |
| `ok` | `#2B7A4B` | `#6CCB8E` | success text and borders |
| `warning` | `#8A5300` | `#F0B34A` | warning text and borders |
| `danger` | `#B42318` | `#FF8A7A` | error text, borders, destructive fill |
| `danger-text` | `#FFFFFF` | `#2D0A06` | text on a danger fill |
| `info` | `#1F6A9E` | `#7CC0EE` | information text and borders |
| `star` | `#B87100` | `#F2B01E` | rating stars |
| `chart-ebook` | `#2373B8` | `#5DA8E8` | charts: ebooks |
| `chart-audiobook` | `#C2410C` | `#F2884B` | charts: audiobooks |
| `chart-other` | `#877673` | `#8A7A7D` | charts: everything else |
| `logo` | `#CF034C` | `#CF034C` | the raspberry of the logo, for contrast checks of the mark itself |

| Reader theme | Background | Text | Link | Stored as |
| --- | --- | --- | --- | --- |
| paper | `#FDFAF4` | `#2A1F1E` | `#A80240` | `light` |
| sepia | `#F4ECD8` | `#433422` | `#8A1B45` | `sepia` |
| night | `#141011` | `#DDD3CE` | `#FF8FB0` | `dark` |
<!-- tokens:end -->

Derived tints (`accent-soft`, `danger-soft`, `ok-soft`, `warning-soft`, `info-soft`) are
`color-mix()` of the colour into `surface`, so they follow both themes by themselves.

Other tokens that are not colours: `--font-heading`, `--font-ui`, `--font-mono`, `--text-xs` to
`--text-3xl`, `--radius-sm`, `--radius`, `--radius-lg`, `--radius-pill`, `--space-1` to `--space-8`,
`--shadow-sm`, `--shadow-md`, `--shadow-lg`, `--shadow-color`, `--ease`, `--duration-fast`,
`--duration`.

### Reader themes

The EPUB reader (and later the comic reader) has its own three themes, independent of the app theme,
because reading for an hour is not the same as using a menu. Body text must reach **7:1** (AAA).
`auto` follows the app theme. The stored names are older than the brand names (`light`, `sepia`,
`dark`) and stay so that saved preferences keep working.

- **Paper** (`light`): a white with a trace of cream, ink text.
- **Sepia**: the classic warm page, brown text.
- **Night** (`dark`): not pure black and not pure white (light text at about 12:1) so that long
  reading does not glare.
- The comic reader sits on `ink-950` `#120D0C` in every theme: artwork is judged against black,
  and the chrome around it uses the dark tokens.
- A PDF page is white paper in every theme; its surroundings use the tokens.

### Contrast (WCAG 2.x)

Every text/background pair above is computed by `contrast.py` from `tokens.json`. Minimum: 4.5:1 for
normal text, 3:1 for large text and for interface graphics (the outline of an input, the focus ring,
stars, chart colours, the logo mark). Run `python docs/brand/contrast.py --check`; the same check
runs in `just test` (`web/src/lib/theme.test.ts`), so a colour that fails cannot be merged.

In dark mode raspberry `#CF034C` is only 3.1 to 3.4:1 on the backgrounds: fine for the logo, too weak
for links and small text. The dark accent is therefore the lighter **Raspberry 400** `#FF6A95`
(6.9:1 on `bg`), with dark text `#2B0612` on filled accent buttons.

<!-- contrast:start -->
#### light

| Foreground | Background | Ratio | Min | |
| --- | --- | ---: | ---: | --- |
| `text` #211817 | `bg` #FEF8EF | 16.47 | 4.5 | pass |
| `text` #211817 | `surface` #FFFDFA | 17.13 | 4.5 | pass |
| `text` #211817 | `surface-raised` #FFFFFF | 17.39 | 4.5 | pass |
| `muted` #6B5A57 | `bg` #FEF8EF | 6.17 | 4.5 | pass |
| `muted` #6B5A57 | `surface` #FFFDFA | 6.41 | 4.5 | pass |
| `muted` #6B5A57 | `surface-raised` #FFFFFF | 6.51 | 4.5 | pass |
| `accent` #CF034C | `bg` #FEF8EF | 5.27 | 4.5 | pass |
| `accent` #CF034C | `surface` #FFFDFA | 5.49 | 4.5 | pass |
| `accent` #CF034C | `surface-raised` #FFFFFF | 5.57 | 4.5 | pass |
| `accent-hover` #A80240 | `bg` #FEF8EF | 7.24 | 4.5 | pass |
| `accent-hover` #A80240 | `surface` #FFFDFA | 7.53 | 4.5 | pass |
| `accent-text` #FFFFFF | `accent` #CF034C | 5.57 | 4.5 | pass |
| `accent-text` #FFFFFF | `accent-hover` #A80240 | 7.64 | 4.5 | pass |
| `focus` #CF034C | `bg` #FEF8EF | 5.27 | 3 | pass |
| `focus` #CF034C | `surface` #FFFDFA | 5.49 | 3 | pass |
| `border-strong` #877673 | `bg` #FEF8EF | 4.08 | 3 | pass |
| `border-strong` #877673 | `surface` #FFFDFA | 4.25 | 3 | pass |
| `ok` #2B7A4B | `bg` #FEF8EF | 4.99 | 4.5 | pass |
| `ok` #2B7A4B | `surface` #FFFDFA | 5.19 | 4.5 | pass |
| `warning` #8A5300 | `bg` #FEF8EF | 5.99 | 4.5 | pass |
| `warning` #8A5300 | `surface` #FFFDFA | 6.23 | 4.5 | pass |
| `danger` #B42318 | `bg` #FEF8EF | 6.23 | 4.5 | pass |
| `danger` #B42318 | `surface` #FFFDFA | 6.47 | 4.5 | pass |
| `danger-text` #FFFFFF | `danger` #B42318 | 6.57 | 4.5 | pass |
| `info` #1F6A9E | `bg` #FEF8EF | 5.50 | 4.5 | pass |
| `info` #1F6A9E | `surface` #FFFDFA | 5.72 | 4.5 | pass |
| `star` #B87100 | `surface` #FFFDFA | 3.83 | 3 | pass |
| `chart-ebook` #2373B8 | `surface` #FFFDFA | 4.91 | 3 | pass |
| `chart-audiobook` #C2410C | `surface` #FFFDFA | 5.10 | 3 | pass |
| `chart-other` #877673 | `surface` #FFFDFA | 4.25 | 3 | pass |
| `logo` #CF034C | `bg` #FEF8EF | 5.27 | 3 | pass |
| `logo` #CF034C | `surface` #FFFDFA | 5.49 | 3 | pass |

#### dark

| Foreground | Background | Ratio | Min | |
| --- | --- | ---: | ---: | --- |
| `text` #F6EDE7 | `bg` #171112 | 16.16 | 4.5 | pass |
| `text` #F6EDE7 | `surface` #211819 | 15.04 | 4.5 | pass |
| `text` #F6EDE7 | `surface-raised` #2C2123 | 13.48 | 4.5 | pass |
| `muted` #B9A9AB | `bg` #171112 | 8.29 | 4.5 | pass |
| `muted` #B9A9AB | `surface` #211819 | 7.71 | 4.5 | pass |
| `muted` #B9A9AB | `surface-raised` #2C2123 | 6.91 | 4.5 | pass |
| `accent` #FF6A95 | `bg` #171112 | 6.88 | 4.5 | pass |
| `accent` #FF6A95 | `surface` #211819 | 6.41 | 4.5 | pass |
| `accent` #FF6A95 | `surface-raised` #2C2123 | 5.74 | 4.5 | pass |
| `accent-hover` #FF8FB0 | `bg` #171112 | 8.72 | 4.5 | pass |
| `accent-hover` #FF8FB0 | `surface` #211819 | 8.11 | 4.5 | pass |
| `accent-text` #2B0612 | `accent` #FF6A95 | 6.81 | 4.5 | pass |
| `accent-text` #2B0612 | `accent-hover` #FF8FB0 | 8.62 | 4.5 | pass |
| `focus` #FF8FB0 | `bg` #171112 | 8.72 | 3 | pass |
| `focus` #FF8FB0 | `surface` #211819 | 8.11 | 3 | pass |
| `border-strong` #8A7A7D | `bg` #171112 | 4.59 | 3 | pass |
| `border-strong` #8A7A7D | `surface` #211819 | 4.27 | 3 | pass |
| `ok` #6CCB8E | `bg` #171112 | 9.39 | 4.5 | pass |
| `ok` #6CCB8E | `surface` #211819 | 8.74 | 4.5 | pass |
| `warning` #F0B34A | `bg` #171112 | 10.00 | 4.5 | pass |
| `warning` #F0B34A | `surface` #211819 | 9.30 | 4.5 | pass |
| `danger` #FF8A7A | `bg` #171112 | 8.15 | 4.5 | pass |
| `danger` #FF8A7A | `surface` #211819 | 7.58 | 4.5 | pass |
| `danger-text` #2D0A06 | `danger` #FF8A7A | 7.92 | 4.5 | pass |
| `info` #7CC0EE | `bg` #171112 | 9.45 | 4.5 | pass |
| `info` #7CC0EE | `surface` #211819 | 8.79 | 4.5 | pass |
| `star` #F2B01E | `surface` #211819 | 9.10 | 3 | pass |
| `chart-ebook` #5DA8E8 | `surface` #211819 | 6.81 | 3 | pass |
| `chart-audiobook` #F2884B | `surface` #211819 | 6.94 | 3 | pass |
| `chart-other` #8A7A7D | `surface` #211819 | 4.27 | 3 | pass |
| `logo` #CF034C | `bg` #171112 | 3.35 | 3 | pass |
| `logo` #CF034C | `surface` #211819 | 3.12 | 3 | pass |

#### reader paper

| Foreground | Background | Ratio | Min | |
| --- | --- | ---: | ---: | --- |
| `text` #2A1F1E | `background` #FDFAF4 | 15.35 | 7 | pass |
| `link` #A80240 | `background` #FDFAF4 | 7.34 | 4.5 | pass |

#### reader sepia

| Foreground | Background | Ratio | Min | |
| --- | --- | ---: | ---: | --- |
| `text` #433422 | `background` #F4ECD8 | 10.18 | 7 | pass |
| `link` #8A1B45 | `background` #F4ECD8 | 7.68 | 4.5 | pass |

#### reader night

| Foreground | Background | Ratio | Min | |
| --- | --- | ---: | ---: | --- |
| `text` #DDD3CE | `background` #141011 | 12.85 | 7 | pass |
| `link` #FF8FB0 | `background` #141011 | 8.82 | 4.5 | pass |

0 pair(s) below their minimum.
<!-- contrast:end -->

## Typography

| Role | Font | Weights | Why |
| --- | --- | --- | --- |
| Headings, wordmark, cover placeholders | **Young Serif** | 400 | A soft, slightly calligraphic serif with warm, round forms: it carries the curls of the logo into text. One weight, so it is also the lightest option (27 KB latin). |
| Interface and body | **Atkinson Hyperlegible Next** | 400, 700 | Designed by the Braille Institute for legibility: letters are told apart on purpose (I, l, 1, O, 0). That suits an app for people who read a lot, and it is friendly rather than neutral. |
| Code and numbers in logs | system monospace | 400 | no download |

Both are **SIL Open Font License 1.1**, shipped with their licence files in `web/static/fonts/`
(`OFL-young-serif.txt`, `OFL-atkinson-hyperlegible-next.txt`). The files come from the Fontsource
packages `@fontsource/young-serif` and `@fontsource/atkinson-hyperlegible-next` (version 5.3.1),
unchanged: woff2, split into `latin` and `latin-ext` with `unicode-range`, so a browser downloads
latin-ext only when a page needs it. Typical page load: about 12 + 13 + 27 = 52 KB of fonts.
`font-display: swap` shows the fallback at once; the fallbacks are Georgia for headings and the
system UI font for the rest. No external origin: ADR 0009 allows `font-src 'self' data: blob:`.

Why not a system stack: it costs nothing, but then moreader looks different on every device and the
logo's calligraphic warmth is lost. 52 KB, cached forever, was judged worth it. The EPUB reader does
not use these fonts: the book's own fonts or the reader's settings apply inside the book.

Scale (rem; the root is 16 px, never set it in px so that the user's browser setting works):

| Token | Size | Use |
| --- | --- | --- |
| `--text-xs` | 0.8125 (13 px) | badges, captions |
| `--text-sm` | 0.875 (14 px) | hints, secondary lines, small buttons |
| `--text-base` | 1 (16 px) | body, inputs, buttons |
| `--text-lg` | 1.125 (18 px) | h3, lead text |
| `--text-xl` | 1.375 (22 px) | h2, wordmark |
| `--text-2xl` | 1.75 (28 px) | h1 |
| `--text-3xl` | 2.25 (36 px) | hero (login, empty states) |

Line height 1.55 for body, 1.2 for headings. Bold is 700 and is used for buttons, the current item
and emphasis; there is no 500 or 600 (a request for them resolves to 400 and 700). h1 and h2 are
Young Serif; h3 and below are Atkinson bold. No italics in the interface (the browser synthesises one
if a book title needs it).

## Shape, space, depth

- **Radii:** `--radius-sm` 8 px (inputs, buttons, alerts), `--radius` 12 px (cards), `--radius-lg`
  18 px (sheets, dialogs), `--radius-pill` (badges, chips). Covers keep 6 px: they are books.
- **Spacing:** a 4 px grid in rem, `--space-1` 0.25 to `--space-8` 4. Page padding
  `clamp(1rem, 4vw, 2rem)`, content at most 72 rem wide.
- **Shadows:** warm and soft. `--shadow-sm` for cards and covers, `--shadow-md` for tooltips,
  `--shadow-lg` for menus and panels. The shadow colour is a token (`33 24 23` in light, black in
  dark). On dark, depth is mostly shown by the lighter `surface-raised`, the shadow is a bonus.
- **Borders:** `--border` for decoration, `--border-strong` for anything the user must find (inputs,
  segmented controls): 3:1 against the surface.
- **Focus:** one ring everywhere, `outline: 2px solid var(--focus)` with 2 px offset, on
  `:focus-visible` only. Never remove an outline without replacing it. Inputs show it as a border
  colour plus the ring.

### Icons

Line icons, **2 px stroke at 24 px, round caps and round joins**, no fills except for the current
state (a filled heart or star). The rounded ends echo the curls of the logo. Colour is `currentColor`:
icons take the colour of the text next to them. An icon-only button always has an accessible name.
Do not mix in filled or sharp icon sets. (There is no icon library yet; the few icons in the client
are inline SVG. Prefer drawing in this style over adding a dependency.)

### Motion

Short and quiet: `--duration-fast` 120 ms for hover and colour, `--duration` 200 ms for opening and
closing, easing `--ease` (a soft ease-out). Nothing bounces, nothing loops except a progress
indicator. `prefers-reduced-motion: reduce` collapses every transition and animation to an instant
change (one rule in `app.css`); new animation code must not need it to be correct.

## In the web client

- `web/src/styles/tokens.css`: the tokens, light, dark by media query, dark by attribute.
- `web/src/styles/fonts.css`: the `@font-face` rules. `web/src/app.css`: base elements and the shared
  classes (`.btn`, `.card`, `.field`, `.alert`, `.muted`).
- `web/src/lib/theme.ts` (pure, tested) and `theme.svelte.ts` (state): the preference
  (`system`, `light`, `dark`) in `localStorage` under `moreader.theme`, read and written inside
  `try/catch`, applied as `data-theme` on `<html>`. `system` removes the attribute, and the CSS then
  follows `prefers-color-scheme`. The choice is in Settings, "Appearance". The EPUB reader's `auto`
  theme follows the resolved app theme.
- `web/static/manifest.webmanifest`: name `moreader`, `display: standalone`, theme colour raspberry,
  background ivory, icons 192, 512 and maskable 512. Linked from `app.html`.
- To change a colour: edit `tokens.json`, mirror it in `tokens.css` (and `reader/settings.ts` for a
  reader theme), run `python docs/brand/contrast.py --update`. `theme.test.ts` fails if the three
  disagree or a pair is below its minimum, and if a `.svelte` file contains a raw `#hex` or `rgb()`
  colour.

### First paint, the trade-off

The theme attribute is set by a module that the root layout imports, not by an inline script,
because ADR 0009 forbids inline scripts (`script-src 'self'` plus one hash for SvelteKit's own
bootstrap). The module runs when the app script has loaded, before the first component is drawn, but
after the browser has painted the page background once. So:

- With `system` (the default) nothing flashes: the CSS follows the system by itself.
- Someone who chose **dark on a light system** (or light on a dark system) can see the system-coloured
  background for a moment on a cold load, until the script arrives. On a local network that is a few
  tens of milliseconds; on a slow connection it is visible. Later page changes do not flash (the app
  is a single page).

Accepted instead of weakening the CSP with a second hash or a nonce. If it turns out to bother
people, the fix is a small separate file `theme-init.js` loaded by a blocking
`<script src>` in `app.html` (allowed by `script-src 'self'`, no CSP change): it costs one more
request that blocks rendering, which is why it is not done now.

## Open points

- One-colour ivory logo for raspberry backgrounds (not delivered).
- A 16 px logo variant (the favicon is the 32 px file scaled down) and an SVG of the logo.
- Android: the same tokens as Compose `ColorScheme` (light and dark) and the same two fonts; the
  Android client should read `tokens.json`.
