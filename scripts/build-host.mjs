// Membangun fusionget-host dan menaruhnya di lokasi yang diminta `externalBin` Tauri.
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync } from "node:fs";

const triple =
  process.env.TAURI_ENV_TARGET_TRIPLE ??
  execFileSync("rustc", ["-vV"], { encoding: "utf8" }).match(/^host: (.+)$/m)[1];
const exe = triple.includes("windows") ? ".exe" : "";
// Target terpisah agar tidak bertabrakan dengan salinan Tauri di target/.
execFileSync("cargo", ["build", "--release", "-p", "fusionget-host", "--target", triple, "--target-dir", "target/host"], { stdio: "inherit" });
mkdirSync("src-tauri/binaries", { recursive: true });
copyFileSync(`target/host/${triple}/release/fusionget-host${exe}`, `src-tauri/binaries/fusionget-host-${triple}${exe}`);
