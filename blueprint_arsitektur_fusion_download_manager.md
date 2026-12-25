# FusionGet (Fusion Download Manager) — Architecture & Development Blueprint

Dokumen ini adalah panduan arsitektur teknis untuk membangun **FusionGet**, sebuah aplikasi *download manager* desktop yang ringan, cepat, dan dibangun **tanpa alat pengunduh pihak ketiga**, menggunakan **Rust**, **Tauri v2**, **Vue 3**, dan **Ekstensi Browser (Chrome/Edge Manifest V3)**.

---

## 1. Identitas & Konvensi Proyek

| Properti | Nilai |
| :--- | :--- |
| **Nama Aplikasi** | FusionGet (subjudul: Fusion Download Manager) |
| **Nama Paket / Repo** | `fusionget` |
| **ID Aplikasi** | `com.fusionget.desktop` |
| **Native Messaging Host ID** | `com.fusionget.host` |
| **Binary Native Host** | `fusionget-host.exe` (Windows) / `fusionget-host` (macOS/Linux) |
| **Nama Ekstensi Browser** | FusionGet Integration |

---

## 2. Gambaran Umum Arsitektur

Arsitektur FusionGet dibagi menjadi **4 lapisan terpisah** yang berkomunikasi secara lokal:

```text
[ Chrome / Edge Browser ]
   ├── content.js       (Inject tombol "Download this video" & baca metadata halaman)
   └── background.js    (Sniff WebRequest, Content-Type, Header & Cookies)
            │
            ▼ (Native Messaging API: stdin/stdout JSON)
[ Native Messaging Host (fusionget-host) ]
            │
            ▼ (Local IPC: Named Pipe / Unix Domain Socket)
[ Tauri v2 Desktop App (Rust Core Engine) ]
   ├── Downloader       (HTTP Multi-Thread Range Request & HLS/DASH Parser)
   ├── SQLite DB        (Riwayat & Resume State per segmen)
   ├── Muxer            (FFmpeg Sidecar: -c copy tanpa re-encoding)
   └── System Tray      (Berjalan di latar belakang)
            │
            ▼ (Tauri Events / IPC)
[ Frontend UI (Vue 3 + TypeScript) ]
```

---

## 3. Detail Setiap Komponen

### A. Ekstensi Browser (`extension/` — Manifest V3)
Berfungsi sebagai "mata" untuk mendeteksi aliran media langsung dari trafik browser:
* **`background.js` (Service Worker):**
  * Memantau trafik menggunakan `chrome.webRequest.onHeadersReceived` dan `onBeforeSendHeaders` untuk menangkap `Referer`, `User-Agent`, dan `Origin`.
  * Memfilter respons berdasarkan `Content-Type`:
    * Media langsung: `video/mp4`, `video/webm`, `audio/mpeg`, `audio/mp4`.
    * Streaming Manifest: `application/vnd.apple.mpegurl` (`.m3u8` / HLS) dan `application/dash+xml` (`.mpd` / DASH).
  * Mengambil *cookies* domain menggunakan `chrome.cookies.getAll({ url })` agar file yang membutuhkan autentikasi/login tetap dapat diunduh oleh backend Rust.
* **`content.js` (Content Script):**
  * Menyuntikkan tombol melayang (*floating button*) di dekat elemen `<video>` HTML5.
* **Komunikasi ke Desktop:**
  * Memakai `chrome.downloads` untuk mengambil alih unduhan biasa dari browser (fitur inti, bukan hanya video).
  * `Referer` diambil dari data unduhan dan cookie dari `chrome.cookies`, jadi listener header belum diperlukan.
  * Unduhan browser baru dibatalkan setelah aplikasi memastikan server memberi file yang sama. Bila gagal, browser melanjutkan sendiri.
  * Hasil POST, file kecil, mode penyamaran, dan situs yang dikecualikan tetap ditangani browser.
  * Mengirim payload JSON ke Native Host menggunakan `chrome.runtime.sendNativeMessage("com.fusionget.host", …)`.

### B. Jembatan Komunikasi (`native-host/`)
Ekstensi browser berjalan di dalam *sandbox* sehingga membutuhkan perantara binary ringan (`fusionget-host`):
* **Mekanisme Native Messaging:**
  * Browser menjalankan `fusionget-host` dan berkomunikasi melalui `stdin` / `stdout` (format pesan JSON dengan prefix panjang 4-byte little-endian).
  * `fusionget-host` didaftarkan melalui file JSON manifest:
    * **Windows Registry:** `HKCU\Software\Google\Chrome\NativeMessagingHosts\com.fusionget.host`
    * **macOS:** `~/Library/Application Support/Google/Chrome/NativeMessagingHosts/com.fusionget.host.json`
    * **Linux:** `~/.config/google-chrome/NativeMessagingHosts/com.fusionget.host.json`
    * **Edge, Chromium, Brave:** lokasi masing-masing. Browser Snap/Flatpak bisa memblokir native host.
  * `allowed_origins` dibatasi ke ID ekstensi FusionGet.
* **IPC ke Aplikasi Utama:**
  * `fusionget-host` meneruskan pesan ke aplikasi utama Tauri melalui **Named Pipe (Windows)** atau **Unix Domain Socket (macOS/Linux)**.
  * Socket/pipe hanya boleh diakses pengguna yang sama. Cookie hanya disimpan di memori; setelah aplikasi dibuka ulang, klik lagi di browser memperbarui sesinya.
  * Jika aplikasi utama sedang tertutup, `fusionget-host` akan otomatis membangunkan (*spawn*) aplikasi FusionGet.

### C. Core Engine (`crates/core/` — Rust + Tokio)
Engine tidak bergantung pada Tauri, sehingga dapat diuji sendiri dan dipakai ulang.
* **HTTP Multi-Thread / Segmented Downloader:**
  * Crate: `tokio`, `reqwest`.
  * Memeriksa server dengan `GET` + `Range: bytes=0-0`, bukan `HEAD`, karena sebagian server menolak `HEAD`.
  * Memakai HTTP/1.1; HTTP/2 menggabungkan semua segmen ke satu koneksi TCP.
  * Koneksi yang selesai lebih dulu membelah sisa segmen terbesar (*dynamic segmentation*).
  * Koneksi berkurang otomatis bila server menolak dengan 403/429/503.
  * Membagi file menjadi beberapa segmen (misalnya 8 atau 16 koneksi paralel) menggunakan HTTP Header `Range: bytes=start-end`.
  * Setiap *task* `tokio` menulis ke file sementara (`.part`) atau langsung ke *offset* file target menggunakan `seek`.
* **Resume Support & State Management:**
  * Crate: `rusqlite` (SQLite tertanam).
  * `ETag`/`Last-Modified` disimpan dan dikirim sebagai `If-Range`, agar versi file yang berbeda tidak tercampur.
  * Data di-*sync* ke disk sebelum posisinya dicatat, sehingga aman saat aplikasi mati mendadak.
  * Menyimpan daftar antrean, URL, header, serta *byte offset* (`start`, `current`, `end`) setiap segmen agar unduhan dapat dijeda dan dilanjutkan kapan saja.
* **HLS (`.m3u8`) & DASH (`.mpd`) Native Parser:**
  * Crate: `m3u8-rs` untuk HLS dan `dash-mpd-core` untuk DASH.
  * Tiap potongan disimpan sebagai satu file di folder `.part`, sehingga unduhan bisa dilanjutkan. Manifes dimuat ulang setiap kali karena alamat potongan sering kedaluwarsa.
  * Cookie hanya dikirim ke asal manifes, tidak ke server lain yang disebut di dalamnya.
  * Tidak didukung: DRM, siaran langsung, DASH multi-periode, dan stream yang formatnya berganti di tengah.
  * Mengunduh segmen `.ts` / `.m4s` secara paralel dengan batas *concurrency*.
  * Mendukung dekripsi `AES-128` standar (crate `aes` / `cbc`).
* **Muxer (`muxer.rs` — FFmpeg Sidecar):**
  * Bundel binary **FFmpeg** sebagai `externalBin` di konfigurasi Tauri v2. Binary `fusionget-ffmpeg` dibangun dari sumber resmi oleh `scripts/build-ffmpeg.mjs` (LGPL, sekitar 4 MB).
  * Digunakan untuk menggabungkan stream video dan audio terpisah (misal 1080p+) dengan cepat tanpa *re-encoding*:
    ```bash
    ffmpeg -i video_temp.mp4 -i audio_temp.m4a -c copy output.mp4
    ```

### D. Frontend UI (`src/` — Vue 3 + TypeScript)
* **Real-Time Updates:** Rust memancarkan event progres (kecepatan, ETA, status per segmen) setiap `100–250 ms` via Tauri Events (`app.emit`).
* **Fitur Utama UI:**
  * Tab kategori & status: *Active*, *Paused*, *Completed*, *Queued*.
  * Visualisasi bar progres *multi-segment* (menampilkan aktivitas tiap koneksi/thread).
  * Pengaturan batas kecepatan (*speed limiter*) dan jumlah koneksi paralel.
  * Integrasi **System Tray** agar aplikasi bisa tetap aktif di latar belakang.

---

## 4. Struktur Folder Proyek

```text
fusion-dm/
├── crates/core/                # Engine Rust tanpa Tauri
│   ├── src/
│   │   ├── manager.rs          # Antrean dan siklus hidup unduhan
│   │   ├── transfer.rs         # Unduhan multi-segmen, retry, checkpoint
│   │   ├── manifest.rs         # Pembaca HLS dan DASH
│   │   ├── stream.rs           # Unduhan potongan, dekripsi, dan penggabungan
│   │   ├── probe.rs            # Pemeriksaan server
│   │   ├── limiter.rs          # Batas kecepatan
│   │   ├── filename.rs         # Nama file yang aman di semua OS
│   │   └── db.rs               # SQLite
│   └── tests/engine.rs         # Tes terhadap server HTTP lokal
├── src-tauri/                  # Jendela, tray, dan command
├── src/                        # Vue 3 + TypeScript
├── .github/workflows/build.yml # Tes dan installer untuk 3 OS
├── crates/ipc/                 # Protokol host <-> aplikasi
├── native-host/                # Binary fusionget-host
└── extension/                  # Ekstensi Manifest V3
```

---

## 5. Dependensi

Versi terkini ada di `Cargo.toml` dan `package.json`. Tauri tetap di versi 2 selama versi 3 masih alpha.

---

## 6. Roadmap

1. **Tahap 1 — Engine (selesai):** multi-segmen, jeda/lanjut, antrean, batas kecepatan, SQLite.
2. **Tahap 2 — UI desktop (selesai):** daftar unduhan, progres per segmen, pengaturan, system tray.
3. **Tahap 3 — Ekstensi browser dan native host (selesai):** pengambilalihan unduhan, menu klik kanan, cookie, dan referer.
4. **Tahap 4 — Deteksi video, HLS/DASH, dan FFmpeg (selesai).**
5. **Tahap 5 — Rilis:** tanda tangan kode (Apple Developer, sertifikat Windows) dan pembaruan otomatis.

**Di luar cakupan:** extractor untuk situs tertentu. Proteksinya sering berubah, pengunduhan umumnya melanggar ketentuan layanan,
dan ekstensinya berisiko ditolak Chrome Web Store.
