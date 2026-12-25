import { t } from "./i18n";

const units = ["B", "KB", "MB", "GB", "TB"];

export function bytes(value: number): string {
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit++;
  }
  const digits = unit === 0 || value >= 100 ? 0 : 1;
  return `${value.toLocaleString(t.value.locale, { maximumFractionDigits: digits })} ${units[unit]}`;
}

export function duration(seconds: number): string {
  const minutes = Math.floor(seconds / 60);
  if (minutes < 1) return t.value.seconds(seconds);
  if (minutes < 60) return t.value.minutes(minutes, seconds % 60);
  const hours = Math.floor(minutes / 60);
  return hours < 24 ? t.value.hours(hours, minutes % 60) : t.value.overADay;
}

export const dateTime = (time: number) =>
  new Date(time).toLocaleString(t.value.locale, { dateStyle: "medium", timeStyle: "short" });
