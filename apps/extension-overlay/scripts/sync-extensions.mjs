import { copyFileSync, cpSync, existsSync, mkdirSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const rootDir = resolve(here, "..");
const bundleSrc = resolve(rootDir, "dist/content-panel.js");
const sharedDir = resolve(rootDir, "../../browser-extensions/shared");
const chromiumDir = resolve(rootDir, "../../browser-extensions/chromium");
const braveDir = resolve(rootDir, "../../browser-extensions/brave");
const firefoxDir = resolve(rootDir, "../../browser-extensions/firefox");

const sharedFiles = [
  "media-coordinator.js",
  "background-core.js",
  "confirm-download.html",
  "confirm-download.js",
];

if (!existsSync(bundleSrc)) {
  throw new Error(`Missing build asset at ${bundleSrc}`);
}
for (const name of sharedFiles) {
  const full = resolve(sharedDir, name);
  if (!existsSync(full)) {
    throw new Error(`Missing shared asset at ${full}`);
  }
}

const extDirs = [
  resolve(rootDir, "../../browser-extensions/opera-gx"),
  chromiumDir,
  braveDir,
  firefoxDir,
];

for (const dir of extDirs) {
  mkdirSync(dir, { recursive: true });
  copyFileSync(bundleSrc, resolve(dir, "content-panel.js"));
  copyFileSync(resolve(sharedDir, "media-coordinator.js"), resolve(dir, "media-coordinator.js"));
  copyFileSync(resolve(sharedDir, "background-core.js"), resolve(dir, "background.js"));
  copyFileSync(resolve(sharedDir, "confirm-download.html"), resolve(dir, "confirm-download.html"));
  copyFileSync(resolve(sharedDir, "confirm-download.js"), resolve(dir, "confirm-download.js"));
  console.log(`Synced extension bundle, worker, and confirm dialog to ${dir}`);
}

// Keep Brave and Firefox popup assets and icons synchronized with the standard WebExtension popup UI.
for (const targetDir of [braveDir, firefoxDir]) {
  for (const popupAsset of ["popup.html", "popup.css", "popup.js"]) {
    copyFileSync(resolve(chromiumDir, popupAsset), resolve(targetDir, popupAsset));
  }
  cpSync(resolve(chromiumDir, "icons"), resolve(targetDir, "icons"), {
    recursive: true,
  });
  console.log(`Synced popup assets and icons to ${targetDir}`);
}
