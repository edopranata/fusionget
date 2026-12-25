// Membangun FFmpeg minimal (LGPL 2.1+) dari kode sumber resmi. FusionGet hanya memakainya
// untuk menggabungkan video dan audio tanpa encode ulang, jadi hampir semua fitur dimatikan.
// Di Windows, jalankan dari shell MSYS2 (MINGW64 atau CLANGARM64).
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { chmodSync, copyFileSync, existsSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { availableParallelism } from "node:os";

const VERSION = "9.0.3";
const SHA256 = "ca9648b3add91f598ae8fecdddc18d8e58adc210efff22fd14a3ed39664aa7da";
const OPTIONS = [
  "--disable-everything", "--disable-autodetect", "--disable-doc", "--disable-network", "--disable-debug",
  "--disable-ffplay", "--disable-ffprobe", "--disable-avdevice", "--disable-x86asm", "--enable-small",
  "--enable-protocol=file,concatf",
  "--enable-demuxer=mov,mpegts,aac,ac3,eac3,mp3,matroska",
  "--enable-muxer=mp4,ipod,matroska,webm",
  "--enable-parser=h264,hevc,aac,aac_latm,ac3,mpegaudio,opus,vp8,vp9,av1",
  "--enable-decoder=h264,hevc,aac,ac3,eac3,mp3,opus,vp8,vp9",
  "--enable-bsf=aac_adtstoasc,extract_extradata,h264_mp4toannexb,hevc_mp4toannexb,vp9_superframe",
];

async function download() {
  const response = await fetch(`https://ffmpeg.org/releases/ffmpeg-${VERSION}.tar.xz`);
  if (!response.ok) throw new Error(`Unduhan FFmpeg gagal: HTTP ${response.status}`);
  const archive = Buffer.from(await response.arrayBuffer());
  const digest = createHash("sha256").update(archive).digest("hex");
  if (digest !== SHA256) throw new Error(`Checksum FFmpeg tidak cocok: ${digest}`);
  return archive;
}

// `--source <folder>` hanya menyimpan kode sumbernya, untuk disertakan dalam rilis.
if (process.argv[2] === "--source") {
  writeFileSync(`${process.argv[3]}/ffmpeg-${VERSION}.tar.xz`, await download());
  process.exit(0);
}

const triple =
  process.env.TAURI_ENV_TARGET_TRIPLE ??
  execFileSync("rustc", ["-vV"], { encoding: "utf8" }).match(/^host: (.+)$/m)[1];
const windows = triple.includes("windows");
const exe = windows ? ".exe" : "";
const output = `src-tauri/binaries/fusionget-ffmpeg-${triple}${exe}`;
if (existsSync(output)) process.exit(0);

const dir = `target/ffmpeg/${triple}`;
rmSync(dir, { recursive: true, force: true });
mkdirSync(dir, { recursive: true });
writeFileSync(`${dir}/source.tar.xz`, await download());

const options = [...OPTIONS];
const env = { ...process.env };
if (windows) options.push("--extra-ldflags=-static");
if (triple.endsWith("apple-darwin")) {
  const arch = triple.startsWith("aarch64") ? "arm64" : "x86_64";
  options.push(`--arch=${arch}`, `--cc='clang -arch ${arch}'`, "--enable-cross-compile", "--target-os=darwin");
  env.MACOSX_DEPLOYMENT_TARGET = "12.0"; // sama dengan minimumSystemVersion
}
const script = [
  "set -e",
  "tar xJf source.tar.xz --strip-components 1",
  `./configure ${options.join(" ")}`,
  `make -j${availableParallelism()} ffmpeg${exe}`,
].join("\n");
execFileSync("sh", ["-c", script], { cwd: dir, env, stdio: "inherit" });
mkdirSync("src-tauri/binaries", { recursive: true });
copyFileSync(`${dir}/ffmpeg${exe}`, output);
chmodSync(output, 0o755);
