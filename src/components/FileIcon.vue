<script setup lang="ts">
import { Disc3, File, FileArchive, FileImage, FileMusic, FilePlay, FileText, Package, type LucideIcon } from "@lucide/vue";
import { computed } from "vue";
import type { Download } from "../api";

const props = defineProps<{ download: Download }>();

const types: [LucideIcon, string][] = [
  [FilePlay, "mp4 mkv webm mov avi m4v ts mpg mpeg"],
  [FileMusic, "mp3 m4a flac wav ogg opus aac"],
  [FileImage, "jpg jpeg png gif webp svg avif heic bmp tiff"],
  [FileArchive, "zip rar 7z gz xz bz2 zst tar tgz"],
  [Disc3, "iso img"],
  [Package, "exe msi dmg pkg deb rpm appimage apk"],
  [FileText, "pdf doc docx xls xlsx ppt pptx odt ods txt md csv epub"],
];
const icon = computed(() => {
  if (props.download.kind !== "file") return FilePlay;
  const extension = props.download.fileName.split(".").pop()?.toLowerCase() ?? "";
  return types.find(([, list]) => list.split(" ").includes(extension))?.[0] ?? File;
});
</script>

<template>
  <component :is="icon" class="file-icon" />
</template>
