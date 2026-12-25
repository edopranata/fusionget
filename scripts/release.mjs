// Menyiapkan rilis.
//   node scripts/release.mjs check <tag>           nomor versi di semua berkas harus sama dengan tag
//   node scripts/release.mjs notes <tag>           catatan rilis dari CHANGELOG.md
//   node scripts/release.mjs collect <tag> <dari> <ke>   kumpulkan paket + latest.json untuk updater
import { copyFileSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";

const [command, tag, from, to] = process.argv.slice(2);
const version = tag.replace(/^v/, "");
const json = (path) => JSON.parse(readFileSync(path, "utf8"));

function notes() {
  const text = readFileSync("CHANGELOG.md", "utf8");
  const section = text.split(/^## /m).find((part) => part.startsWith(`[${version}]`));
  if (!section) throw new Error(`CHANGELOG.md belum memuat [${version}]`);
  return section.split("\n").slice(1).join("\n").trim();
}

function check() {
  const found = {
    "Cargo.toml": readFileSync("Cargo.toml", "utf8").match(/^version = "(.+)"$/m)[1],
    "package.json": json("package.json").version,
    "src-tauri/tauri.conf.json": json("src-tauri/tauri.conf.json").version,
    "extension/manifest.json": json("extension/manifest.json").version,
  };
  const wrong = Object.entries(found).filter(([, value]) => value !== version);
  if (wrong.length) throw new Error(`Versi tidak sama dengan ${tag}: ${JSON.stringify(Object.fromEntries(wrong))}`);
  notes();
}

function collect() {
  // [pola berkas, nama di rilis, target updater]
  const v = `FusionGet-${version}`;
  const packages = [
    [/^macos-latest\/.*\.dmg$/, `${v}-macos-apple-silicon.dmg`],
    [/^macos-intel\/.*\.dmg$/, `${v}-macos-intel.dmg`],
    [/^macos-latest\/.*\.app\.tar\.gz$/, `${v}-macos-apple-silicon.app.tar.gz`, "darwin-aarch64"],
    [/^macos-intel\/.*\.app\.tar\.gz$/, `${v}-macos-intel.app.tar.gz`, "darwin-x86_64"],
    [/^windows-latest\/.*-setup\.exe$/, `${v}-windows-x64-setup.exe`, "windows-x86_64-nsis"],
    [/^ubuntu-22\.04\/.*\.AppImage$/, `${v}-linux-x64.AppImage`, "linux-x86_64-appimage"],
    [/^ubuntu-22\.04\/.*\.deb$/, `${v}-linux-x64.deb`, "linux-x86_64-deb"],
    [/^ubuntu-22\.04\/.*\.rpm$/, `${v}-linux-x64.rpm`, "linux-x86_64-rpm"],
  ];
  const files = readdirSync(from, { recursive: true }).map((path) => path.replaceAll("\\", "/"));
  const platforms = {};
  mkdirSync(to, { recursive: true });
  for (const [pattern, name, target] of packages) {
    const matches = files.filter((path) => pattern.test(path));
    if (matches.length !== 1) throw new Error(`${name}: harus ada tepat satu berkas, ditemukan ${matches.length}`);
    copyFileSync(join(from, matches[0]), join(to, name));
    if (!target) continue;
    if (!files.includes(`${matches[0]}.sig`)) {
      // Tanpa ini aplikasi tetap terpasang, tetapi harus diperbarui manual.
      if (/deb|rpm/.test(target)) { console.warn(`${name}: tanpa tanda tangan updater`); continue; }
      throw new Error(`${name}: tanda tangan updater tidak ada`);
    }
    platforms[target] = {
      url: `https://github.com/${process.env.GITHUB_REPOSITORY}/releases/download/${tag}/${name}`,
      signature: readFileSync(join(from, `${matches[0]}.sig`), "utf8"),
    };
  }
  const manifest = { version, notes: notes(), pub_date: new Date().toISOString(), platforms };
  writeFileSync(join(to, "latest.json"), JSON.stringify(manifest, null, 2));
  console.log(readdirSync(to).map((path) => basename(path)).join("\n"));
}

({ check, notes: () => console.log(notes()), collect })[command]();
