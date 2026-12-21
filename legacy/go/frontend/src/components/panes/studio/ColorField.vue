<script setup lang="ts">
import { useId } from "vue";
import { X } from "lucide-vue-next";

// A color as a swatch to pick it and its hex to type. Colors are RRGGBB; one
// with none (what "" stands for: "None", "Text's") can be cleared.

const props = defineProps<{ label: string; none?: string }>();
const model = defineModel<string>({ required: true });
const id = useId();

function typed(e: Event) {
  const input = e.target as HTMLInputElement;
  const v = input.value.trim().replace(/^#/, "");
  if (/^[0-9a-f]{6}$/i.test(v)) model.value = v.toUpperCase();
  else if (/^[0-9a-f]{3}$/i.test(v)) model.value = v.replace(/./g, "$&$&").toUpperCase();
  else if (v === "" && props.none !== undefined) model.value = "";
  input.value = model.value;
}
</script>

<template>
  <div class="row">
    <label :for="id">{{ label }}</label>
    <div class="color">
      <span class="swatch" :class="{ none: !model }">
        <input
          type="color"
          :value="model ? `#${model.toLowerCase()}` : '#ffffff'"
          :aria-label="`${label}: pick a color`"
          @input="model = ($event.target as HTMLInputElement).value.slice(1).toUpperCase()"
        />
      </span>
      <span class="hex">
        <span aria-hidden="true">#</span>
        <input
          :id="id"
          type="text"
          :value="model"
          :placeholder="none"
          maxlength="7"
          spellcheck="false"
          autocomplete="off"
          @change="typed"
          @keydown.enter="typed"
        />
      </span>
      <button
        v-if="none !== undefined"
        type="button"
        class="clear"
        :disabled="!model"
        :title="`${none}: use no color`"
        :aria-label="`${label}: ${none}`"
        @click="model = ''"
      >
        <X :size="14" :stroke-width="2.4" />
      </button>
    </div>
  </div>
</template>

<style scoped>
.color {
  display: flex;
  align-items: center;
  gap: 8px;
}
.swatch {
  position: relative;
  flex: none;
  width: 28px;
  height: 28px;
}
input[type="color"] {
  width: 100%;
  height: 100%;
  padding: 0;
  border: 1px solid var(--border-strong);
  border-radius: 8px;
  background: var(--field);
  appearance: none;
  cursor: default;
}
input[type="color"]::-webkit-color-swatch-wrapper {
  padding: 2px;
}
input[type="color"]::-webkit-color-swatch {
  border: 0;
  border-radius: 5px;
}
input[type="color"]:focus-visible {
  outline: 2px solid var(--focus);
  outline-offset: 1px;
}
/* No color: a struck-through square. */
.swatch.none::after {
  content: "";
  position: absolute;
  inset: 3px;
  border-radius: 5px;
  background: linear-gradient(
    to top right,
    white calc(50% - 1px),
    var(--danger) calc(50% - 1px) calc(50% + 1px),
    white calc(50% + 1px)
  );
  pointer-events: none;
}
.hex {
  display: inline-flex;
  align-items: center;
  width: 96px;
  height: 28px;
  padding-left: 8px;
  border: 1px solid var(--border-strong);
  border-radius: 7px;
  background: var(--field);
  color: var(--muted);
  font-family: var(--mono);
  font-size: 12px;
}
.hex:focus-within {
  border-color: var(--accent);
  box-shadow: 0 0 0 3px var(--hover);
}
.hex input {
  flex: 1;
  min-width: 0;
  height: 100%;
  padding: 0 6px 0 2px;
  border: 0;
  outline: 0;
  background: transparent;
  color: var(--ink);
  font: inherit;
  text-transform: uppercase;
}
.hex input::placeholder {
  font-family: var(--ui);
  text-transform: none;
  color: var(--muted);
}
.clear {
  display: grid;
  place-items: center;
  width: 24px;
  height: 24px;
  padding: 0;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--muted);
}
.clear:hover:not(:disabled) {
  background: var(--hover);
  color: var(--danger);
}
.clear:disabled {
  opacity: 0.35;
}
.clear:focus-visible {
  outline: 2px solid var(--focus);
}
</style>
