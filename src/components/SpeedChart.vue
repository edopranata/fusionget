<script setup lang="ts">
import { computed, ref } from "vue";
import { bytes } from "../format";
import { t } from "../i18n";
import { HISTORY_MS, type Sample } from "../store";

const props = defineProps<{ samples: Sample[] }>();
const speed = (value: number) => t.value.speed(bytes(value));

const peak = computed(() => Math.max(...props.samples.map((s) => s.speed)));
/** Batas atas sumbu dibulatkan supaya labelnya mudah dibaca dan skalanya tidak terus bergerak. */
const top = computed(() => {
  const unit = 1024 ** Math.max(0, Math.floor(Math.log(Math.max(1, peak.value)) / Math.log(1024)));
  const step = [1, 2, 5, 10, 20, 50, 100, 200, 500].find((n) => n * unit >= peak.value) ?? 1024;
  return step * unit;
});
const points = computed(() => {
  const now = props.samples[props.samples.length - 1].at;
  return props.samples.map((s) => ({
    ...s,
    ago: Math.round((now - s.at) / 1000),
    x: 100 - ((now - s.at) / HISTORY_MS) * 100,
    y: 100 - (s.speed / top.value) * 100,
  }));
});
const line = computed(() => points.value.map((p) => `${p.x},${p.y}`).join(" "));
const area = computed(() => `${points.value[0].x},100 ${line.value} 100,100`);

const pointer = ref<number>();
const hovered = computed(() => {
  const x = pointer.value;
  if (x === undefined) return undefined;
  return points.value.reduce((best, p) => (Math.abs(p.x - x) < Math.abs(best.x - x) ? p : best));
});
function move(event: PointerEvent) {
  const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
  pointer.value = ((event.clientX - box.left) / box.width) * 100;
}
</script>

<template>
  <figure class="chart">
    <figcaption>
      <strong>{{ t.columns.speed }}</strong>
      <span>{{ t.lastMinute }}</span>
      <span class="end">{{ t.peak(speed(peak)) }}</span>
    </figcaption>
    <div class="plot">
      <div class="axis" aria-hidden="true">
        <span>{{ speed(top) }}</span><span>{{ speed(top / 2) }}</span><span>0</span>
      </div>
      <div class="area" @pointermove="move" @pointerleave="pointer = undefined">
        <svg viewBox="0 0 100 100" preserveAspectRatio="none" role="img" :aria-label="`${t.columns.speed}: ${speed(samples[samples.length - 1].speed)}. ${t.peak(speed(peak))}`">
          <path class="grid" d="M0 0H100M0 50H100M0 100H100" />
          <polygon :points="area" />
          <polyline :points="line" />
        </svg>
        <template v-if="hovered">
          <i class="crosshair" :style="{ left: hovered.x + '%' }" />
          <i class="dot" :style="{ left: hovered.x + '%', top: hovered.y + '%' }" />
          <p class="tooltip" :class="{ flip: hovered.x > 55 }" :style="{ left: hovered.x + '%' }">
            <strong>{{ speed(hovered.speed) }}</strong> {{ t.secondsAgo(hovered.ago) }}
          </p>
        </template>
      </div>
    </div>
  </figure>
</template>
