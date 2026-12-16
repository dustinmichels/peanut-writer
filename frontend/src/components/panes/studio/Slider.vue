<script setup lang="ts">
import { computed, useId } from "vue";

// A number as a slider and a box to type it in. The box takes anything in
// min–max (what the backend accepts); the slider spans soft, the usual range,
// when given.

const props = defineProps<{
  label: string;
  min: number;
  max: number;
  step: number;
  unit?: string;
  soft?: [number, number];
}>();
const model = defineModel<number>({ required: true });
const id = useId();

const lo = computed(() => props.soft?.[0] ?? props.min);
const hi = computed(() => props.soft?.[1] ?? props.max);
const fill = computed(
  () =>
    `${(100 * (Math.min(hi.value, Math.max(lo.value, model.value)) - lo.value)) / (hi.value - lo.value)}%`,
);

function set(raw: string) {
  const v = Number(raw);
  if (raw.trim() === "" || !Number.isFinite(v)) return;
  model.value = Math.round(Math.min(props.max, Math.max(props.min, v)) * 1000) / 1000;
}

// The box shows what was kept: a value clamped, or the old one for nonsense.
function typed(e: Event) {
  const input = e.target as HTMLInputElement;
  set(input.value);
  input.value = String(model.value);
}
</script>

<template>
  <div class="row">
    <label :for="id">{{ label }}</label>
    <div class="slider">
      <input
        type="range"
        :min="lo"
        :max="hi"
        :step="step"
        :value="model"
        :aria-label="label"
        :style="{ '--fill': fill }"
        @input="set(($event.target as HTMLInputElement).value)"
      />
      <span class="box">
        <input
          :id="id"
          type="number"
          :min="min"
          :max="max"
          :step="step"
          :value="model"
          @change="typed"
          @keydown.enter="typed"
        />
        <span v-if="unit" class="unit" aria-hidden="true">{{ unit }}</span>
      </span>
    </div>
  </div>
</template>

<style scoped>
.slider {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
}
input[type="range"] {
  flex: 1;
  min-width: 60px;
  height: 18px;
  margin: 0;
  appearance: none;
  background: transparent;
}
input[type="range"]::-webkit-slider-runnable-track {
  height: 4px;
  border-radius: 2px;
  background: linear-gradient(
    to right,
    var(--accent) var(--fill),
    var(--border-strong) var(--fill)
  );
}
input[type="range"]::-webkit-slider-thumb {
  width: 14px;
  height: 14px;
  margin-top: -5px;
  appearance: none;
  border: 2px solid var(--accent);
  border-radius: 50%;
  background: var(--surface);
  box-shadow: 0 1px 3px rgba(80, 40, 10, 0.25);
}
input[type="range"]:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 2px;
  border-radius: 4px;
}
.box {
  display: inline-flex;
  align-items: center;
  flex: none;
  width: 78px;
  height: 28px;
  padding: 0 8px 0 0;
  border: 1px solid var(--border-strong);
  border-radius: 7px;
  background: var(--field);
}
.box:focus-within {
  border-color: var(--accent);
  box-shadow: 0 0 0 3px var(--hover);
}
.box input {
  flex: 1;
  min-width: 0;
  height: 100%;
  padding: 0 0 0 8px;
  border: 0;
  outline: 0;
  background: transparent;
  color: var(--ink);
  font: inherit;
  font-variant-numeric: tabular-nums;
}
.box input::-webkit-inner-spin-button {
  opacity: 0.5;
}
.unit {
  font-size: 11px;
  color: var(--muted);
}
</style>
