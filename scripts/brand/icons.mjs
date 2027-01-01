import { spawnSync } from "node:child_process";
import { copyFileSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const ROOT = resolve(import.meta.dirname, "..", "..");
const ICONS = join(ROOT, "src-tauri", "icons");
const ICO = join(ICONS, "icon.ico");
const REGULAR = "app-icon.svg";
const SMALL = "app-icon-small.svg";
const SMALL_SIZES = [16, 24, 32];
const LARGE_SIZES = [48, 64, 256];
const ICO_SIZES = [32, 16, 24, ...LARGE_SIZES];
const MASTER_SIZE = 1024;
const KEEP = new Set([
  "32x32.png",
  "64x64.png",
  "128x128.png",
  "128x128@2x.png",
  "icon.icns",
  "icon.ico",
  "icon.png",
  "StoreLogo.png",
  "Square150x150Logo.png",
  "Square44x44Logo.png",
]);

function run(command) {
  console.log(`> ${command}`);
  const { status, error } = spawnSync(command, { cwd: ROOT, shell: true, stdio: "inherit" });
  if (error) throw error;
  if (status !== 0) throw new Error(`command failed with status ${status}: ${command}`);
}

function pngSize(png) {
  if (png.length < 24 || png.readUInt32BE(0) !== 0x89504e47 || png.toString("ascii", 12, 16) !== "IHDR") {
    throw new Error("payload is not a PNG");
  }
  return { width: png.readUInt32BE(16), height: png.readUInt32BE(20) };
}

function readRender(dir, size) {
  const png = readFileSync(join(dir, `${size}x${size}.png`));
  const { width, height } = pngSize(png);
  if (width !== size || height !== size) throw new Error(`${dir} ${size}px render is ${width}x${height}`);
  return png;
}

function writeIco(path, frames) {
  const header = Buffer.alloc(6 + 16 * frames.length);
  header.writeUInt16LE(0, 0);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(frames.length, 4);
  let offset = header.length;
  frames.forEach(({ size, png }, index) => {
    const entry = 6 + 16 * index;
    const dimension = size >= 256 ? 0 : size;
    header.writeUInt8(dimension, entry);
    header.writeUInt8(dimension, entry + 1);
    header.writeUInt8(0, entry + 2);
    header.writeUInt8(0, entry + 3);
    header.writeUInt16LE(1, entry + 4);
    header.writeUInt16LE(32, entry + 6);
    header.writeUInt32LE(png.length, entry + 8);
    header.writeUInt32LE(offset, entry + 12);
    offset += png.length;
  });
  writeFileSync(path, Buffer.concat([header, ...frames.map(({ png }) => png)]));
}

function icoSizes(path) {
  const ico = readFileSync(path);
  if (ico.length < 6 || ico.readUInt16LE(0) !== 0 || ico.readUInt16LE(2) !== 1) throw new Error(`${path} is not an ICO`);
  const count = ico.readUInt16LE(4);
  return Array.from({ length: count }, (_, index) => {
    const entry = 6 + 16 * index;
    const declaredWidth = ico.readUInt8(entry) || 256;
    const declaredHeight = ico.readUInt8(entry + 1) || 256;
    const length = ico.readUInt32LE(entry + 8);
    const offset = ico.readUInt32LE(entry + 12);
    const { width, height } = pngSize(ico.subarray(offset, offset + length));
    if (width !== declaredWidth || height !== declaredHeight) {
      throw new Error(`frame ${index} declares ${declaredWidth}x${declaredHeight} but holds ${width}x${height}`);
    }
    return width;
  });
}

run(`pnpm tauri icon ${REGULAR}`);
for (const entry of readdirSync(ICONS)) {
  if (!KEEP.has(entry)) {
    rmSync(join(ICONS, entry), { recursive: true, force: true });
    console.log(`removed src-tauri/icons/${entry}`);
  }
}

const temp = mkdtempSync(join(tmpdir(), "iqleb-icons-"));
try {
  const small = join(temp, "small");
  const large = join(temp, "large");
  run(`pnpm tauri icon ${SMALL} --png ${SMALL_SIZES.join(",")} -o "${small}"`);
  run(`pnpm tauri icon ${REGULAR} --png ${[...LARGE_SIZES, MASTER_SIZE].join(",")} -o "${large}"`);
  writeIco(
    ICO,
    ICO_SIZES.map((size) => ({ size, png: readRender(SMALL_SIZES.includes(size) ? small : large, size) })),
  );
  copyFileSync(join(small, "32x32.png"), join(ICONS, "32x32.png"));
  writeFileSync(join(ROOT, "app-icon.png"), readRender(large, MASTER_SIZE));
  const sizes = icoSizes(ICO);
  console.log(`icon.ico frames: ${sizes.join(", ")}`);
  if (sizes.join(",") !== ICO_SIZES.join(",")) {
    console.error(`expected icon.ico frames ${ICO_SIZES.join(", ")}`);
    process.exitCode = 1;
  }
} finally {
  rmSync(temp, { recursive: true, force: true });
}
