// Draws the icons of the programs from the site's mark (public/favicon.svg) into
// crates/retro-mugen/icons. After the mark changes, run it in docs/ and commit what it writes:
//
//   pnpm run draw-icons
//
// | File                    | For                                                              |
// |-------------------------|------------------------------------------------------------------|
// | retro-mugen.ico         | the Windows programs (build.rs of their crates)                  |
// | retro-mugen.icns        | the macOS app (scripts/package-macos-app.sh)                     |
// | window.png              | the game's window (crates/retro-mugen/src/program.rs)            |
// | android.png             | the Android app, on Android 7 and older                          |
// | android-foreground.png  | the Android app since Android 8, over the color in the Cargo.toml |
// | vita.png                | the PlayStation Vita's home screen                               |

import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import sharp from 'sharp';

const icons = new URL('../../crates/retro-mugen/icons/', import.meta.url);

// The mark is a dark ring, a light ring and a disc with the fighter, all around one center.
const mark = readFileSync(new URL('../public/favicon.svg', import.meta.url), 'utf8');
const whole = mark.slice(mark.indexOf('>') + 1, mark.lastIndexOf('</svg>'));
const disc = whole.slice(whole.indexOf('<clipPath'));
const [centerX, centerY] = [553, 572];
const LIGHT_RING_RADIUS = 515;
const RING_RADIUS = 548;
const RING_COLOR = '#1e2933';

const svg = (viewBox, drawing) =>
  Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="${viewBox}">${drawing}</svg>`);

/** The part of the mark's drawing `radius` around its center. */
const around = (radius) => `${centerX - radius} ${centerY - radius} ${2 * radius} ${2 * radius}`;

/** The mark. Under 32 pixels the light ring is only a blur, so the fighter gets its place. */
const round = (size) =>
  size < 32
    ? svg(
        around(LIGHT_RING_RADIUS),
        `<circle cx="${centerX}" cy="${centerY}" r="${LIGHT_RING_RADIUS}" fill="${RING_COLOR}"/>${disc}`,
      )
    : svg(around(RING_RADIUS), whole);

/** Apple's shape, a rounded square of 824 in a picture of 1024, with the mark inside. */
const macos = svg(
  '0 0 1024 1024',
  `<rect x="100" y="100" width="824" height="824" rx="185" fill="${RING_COLOR}"/>
   <svg x="142" y="142" width="740" height="740" viewBox="${around(LIGHT_RING_RADIUS)}">${whole}</svg>`,
);

/**
 * The mark inside the middle 66 of the picture's 108, which no launcher cuts. The background is the
 * dark ring's color, so a round launcher shows the mark as it is.
 */
const androidForeground = svg(around((LIGHT_RING_RADIUS * 108) / 66), whole);

const drawn = (drawing, size) => sharp(drawing, { density: 300 }).resize(size, size);
const png = (drawing, size) => drawn(drawing, size).png({ compressionLevel: 9 }).toBuffer();

/**
 * The Vita's home screen cuts the picture to a disc, so the mark fills it. The console takes only
 * 128 by 128 pixels with a palette of 8 bits and nothing transparent.
 */
const vita = () =>
  drawn(round(128), 128)
    .flatten({ background: RING_COLOR })
    .png({ palette: true, colors: 256, dither: 0, compressionLevel: 9 })
    .toBuffer();

/** A Windows icon: old programs read only bitmaps, so just the largest size is a PNG. */
async function ico(sizes) {
  const images = await Promise.all(
    sizes.map(async (size) =>
      size === 256 ? png(round(size), size) : bitmap(await drawn(round(size), size).ensureAlpha().raw().toBuffer(), size),
    ),
  );
  const ENTRY = 16;
  const header = Buffer.alloc(6 + ENTRY * sizes.length);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(sizes.length, 4);
  let offset = header.length;
  images.forEach((image, index) => {
    const entry = 6 + ENTRY * index;
    // 256 is written as 0.
    header.writeUInt8(sizes[index] % 256, entry);
    header.writeUInt8(sizes[index] % 256, entry + 1);
    header.writeUInt16LE(1, entry + 4);
    header.writeUInt16LE(32, entry + 6);
    header.writeUInt32LE(image.length, entry + 8);
    header.writeUInt32LE(offset, entry + 12);
    offset += image.length;
  });
  return Buffer.concat([header, ...images]);
}

/** One bitmap of a Windows icon: blue, green, red and alpha from the bottom row up, then a mask. */
function bitmap(rgba, size) {
  const header = Buffer.alloc(40);
  header.writeUInt32LE(40, 0);
  header.writeInt32LE(size, 4);
  // The height counts the mask too.
  header.writeInt32LE(2 * size, 8);
  header.writeUInt16LE(1, 12);
  header.writeUInt16LE(32, 14);
  const pixels = Buffer.alloc(4 * size * size);
  for (let y = 0; y < size; y += 1) {
    for (let x = 0; x < size; x += 1) {
      const [red, green, blue, alpha] = rgba.subarray(4 * (y * size + x));
      pixels.set([blue, green, red, alpha], 4 * ((size - 1 - y) * size + x));
    }
  }
  // Empty: the alpha says what is transparent. Its rows are whole groups of 32 bits.
  const maskRow = 4 * Math.ceil(size / 32);
  return Buffer.concat([header, pixels, Buffer.alloc(maskRow * size)]);
}

/** A macOS icon: PNG files, each with a code for its size. "@2x" is the same size for Retina. */
async function icns() {
  const kinds = [
    ['ic11', 32], // 16@2x
    ['ic12', 64], // 32@2x
    ['ic07', 128],
    ['ic13', 256], // 128@2x
    ['ic08', 256],
    ['ic14', 512], // 256@2x
    ['ic09', 512],
    ['ic10', 1024], // 512@2x
  ];
  const parts = await Promise.all(
    kinds.map(async ([kind, size]) => icnsPart(kind, await png(macos, size))),
  );
  return icnsPart('icns', Buffer.concat(parts));
}

function icnsPart(kind, bytes) {
  const header = Buffer.alloc(8);
  header.write(kind, 'latin1');
  header.writeUInt32BE(8 + bytes.length, 4);
  return Buffer.concat([header, bytes]);
}

mkdirSync(icons, { recursive: true });
const files = {
  'retro-mugen.ico': ico([16, 20, 24, 32, 40, 48, 64, 256]),
  'retro-mugen.icns': icns(),
  'window.png': png(round(128), 128),
  'android.png': png(round(192), 192),
  'android-foreground.png': png(androidForeground, 432),
  'vita.png': vita(),
};
for (const [name, bytes] of Object.entries(files)) {
  writeFileSync(new URL(name, icons), await bytes);
  console.log(`${name}: ${(await bytes).length} bytes`);
}
