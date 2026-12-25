# Merilis FusionGet

1. Pastikan CI di `main` lolos.
2. Samakan nomor versi di `Cargo.toml`, `package.json`, `src-tauri/tauri.conf.json`, dan `extension/manifest.json`.
3. Di `CHANGELOG.md`, ubah `[Unreleased]` menjadi `[x.y.z] - YYYY-MM-DD` dan buat `[Unreleased]` baru di atasnya.
4. Commit, lalu buat tag:

   ```bash
   git tag -a v0.1.0 -m "FusionGet 0.1.0"
   git push origin v0.1.0
   ```

`release.yml` membangun paket untuk macOS (Apple Silicon dan Intel), Windows, dan Linux. Rilis terbit hanya jika
semuanya berhasil. Bila gagal, tidak ada yang terbit: perbaiki, hapus tag, lalu buat lagi.

Rilis tidak ditandai *pre-release*, karena pembaruan otomatis membaca `releases/latest/download/latest.json`
dan GitHub melewatkan pre-release di alamat itu.

## Kunci pembaruan

Setiap paket pembaruan ditandatangani dengan kunci yang tersimpan di dua tempat:

- `~/.tauri/fusionget.key` di komputer pengembang
- secret `TAURI_SIGNING_PRIVATE_KEY` di repo GitHub

**Cadangkan berkas itu.** Bila hilang, aplikasi yang sudah terpasang tidak bisa menerima pembaruan lagi. Bila bocor,
orang lain bisa membuat pembaruan palsu. Jangan pernah memasukkannya ke repo.

## Sertifikat OS

Paket belum memakai sertifikat Apple Developer ID atau Windows code signing, sehingga OS menampilkan peringatan saat
aplikasi pertama kali dibuka. Kunci pembaruan di atas tidak menggantikan sertifikat ini.
