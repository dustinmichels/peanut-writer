<script setup lang="ts" generic="T extends string | number">
import { computed, useId, useTemplateRef, type Component } from "vue";

// A row of choices, one of them chosen: a radio group, so the arrow keys move
// the choice (and Tab skips to the next control).

type Choice<V> = {
  value: V;
  label: string; // its name, and its tooltip when it shows text or icon instead
  text?: string;
  icon?: Component;
};

const props = defineProps<{ label: string; options: Choice<T>[] }>();
const model = defineModel<T>({ required: true });
const id = useId();
const buttons = useTemplateRef<HTMLButtonElement[]>("buttons");

// The one Tab reaches: the chosen one, or the first.
const focusable = computed(() =>
  Math.max(
    0,
    props.options.findIndex((o) => o.value === model.value),
  ),
);

const moves: Record<string, number> = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 };

function key(e: KeyboardEvent, i: number) {
  const n = props.options.length;
  let j: number;
  if (e.key in moves) j = (i + moves[e.key] + n) % n;
  else if (e.key === "Home") j = 0;
  else if (e.key === "End") j = n - 1;
  else return;
  e.preventDefault();
  model.value = props.options[j].value;
  buttons.value?.[j]?.focus();
}
</script>

<template>
  <div class="row">
    <span :id="id">{{ label }}</span>
    <div class="seg" role="radiogroup" :aria-labelledby="id">
      <button
        v-for="(o, i) in options"
        :key="String(o.value)"
        ref="buttons"
        type="button"
        role="radio"
        :aria-checked="o.value === model"
        :aria-label="o.icon || o.text ? o.label : undefined"
        :title="o.icon || o.text ? o.label : ''"
        :tabindex="i === focusable ? 0 : -1"
        @click="model = o.value"
        @keydown="key($event, i)"
      >
        <component :is="o.icon" v-if="o.icon" :size="15" :stroke-width="2.2" />
        <template v-else>{{ o.text ?? o.label }}</template>
      </button>
    </div>
  </div>
</template>

<style scoped>
.seg {
  display: inline-flex;
  flex-wrap: wrap;
  justify-self: start;
  gap: 2px;
  max-width: 100%;
  padding: 2px;
  border-radius: 9px;
  background: var(--panel);
  box-shadow: inset 0 0 0 1px var(--border);
}
button {
  display: inline-grid;
  place-items: center;
  min-width: 30px;
  height: 26px;
  padding: 0 9px;
  border: 0;
  border-radius: 7px;
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: 13px;
  white-space: nowrap;
  cursor: default;
}
button:hover {
  color: var(--ink);
}
button[aria-checked="true"] {
  background: var(--surface);
  color: var(--roast);
  font-weight: 600;
  box-shadow:
    0 0 0 1px var(--border-strong),
    0 1px 2px rgba(80, 40, 10, 0.12);
}
button:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 1px;
}
</style>
