<script setup lang="ts">
import { computed, nextTick, ref } from "vue";
import {
  Bot,
  Check,
  ChevronDown,
  FileCode2,
  FileText,
  ImagePlus,
  Search,
} from "@lucide/vue";

export interface DotDropdownOption {
  value: string;
  label: string;
  subtitle?: string;
  badge?: string;
  iconKind?: "pdf" | "image" | "html" | "file" | "dot" | "none";
}

const props = withDefaults(
  defineProps<{
    modelValue: string;
    options: DotDropdownOption[];
    placeholder?: string;
    searchable?: boolean;
    searchPlaceholder?: string;
    align?: "left" | "right";
    menuWidthClass?: string;
    triggerClass?: string;
    ariaLabel?: string;
  }>(),
  {
    placeholder: "请选择",
    searchable: false,
    searchPlaceholder: "搜索…",
    align: "left",
    menuWidthClass: "w-72",
    triggerClass: "",
    ariaLabel: "下拉选项",
  },
);

const emit = defineEmits<{
  "update:modelValue": [value: string];
  select: [option: DotDropdownOption];
}>();

const open = ref(false);
const query = ref("");
const searchInputRef = ref<HTMLInputElement | null>(null);

const selectedOption = computed(
  () => props.options.find((o) => o.value === props.modelValue) ?? null,
);

const filteredOptions = computed(() => {
  const q = query.value.trim().toLowerCase();
  if (!q) return props.options;
  return props.options.filter(
    (o) =>
      o.label.toLowerCase().includes(q) ||
      Boolean(o.subtitle?.toLowerCase().includes(q)) ||
      Boolean(o.badge?.toLowerCase().includes(q)),
  );
});

async function toggleOpen() {
  open.value = !open.value;
  if (open.value) {
    query.value = "";
    if (props.searchable) {
      await nextTick();
      searchInputRef.value?.focus();
    }
  }
}

function choose(opt: DotDropdownOption) {
  emit("update:modelValue", opt.value);
  emit("select", opt);
  open.value = false;
  query.value = "";
}

function handleKeydown(event: KeyboardEvent) {
  if (event.key === "Escape" && open.value) {
    event.preventDefault();
    open.value = false;
  }
}
</script>

<template>
  <div class="relative min-w-0" @keydown="handleKeydown">
    <button
      type="button"
      :aria-label="ariaLabel"
      :aria-expanded="open"
      class="inline-flex h-7.5 w-full min-w-0 items-center justify-between gap-1.5 rounded-full border border-[var(--ui-line)] bg-[var(--ui-surface)] px-2.5 text-xs font-medium text-[var(--ui-text)] transition hover:border-[var(--ui-line-strong)]"
      :class="triggerClass"
      @click="toggleOpen"
    >
      <span class="flex min-w-0 flex-1 items-center gap-1.5 truncate">
        <FileText
          v-if="selectedOption?.iconKind === 'pdf'"
          :size="13"
          class="shrink-0 text-[var(--ui-danger)]"
        />
        <ImagePlus
          v-else-if="selectedOption?.iconKind === 'image'"
          :size="13"
          class="shrink-0 text-[var(--ui-accent)]"
        />
        <FileCode2
          v-else-if="selectedOption?.iconKind === 'html' || selectedOption?.iconKind === 'file'"
          :size="13"
          class="shrink-0 text-[var(--ui-accent)]"
        />
        <Bot
          v-else-if="selectedOption?.iconKind === 'dot'"
          :size="13"
          class="shrink-0 text-[var(--ui-accent)]"
        />
        <span class="truncate">{{ selectedOption?.label ?? placeholder }}</span>
      </span>
      <ChevronDown
        :size="12.5"
        class="shrink-0 text-[var(--ui-text-muted)] transition-transform"
        :class="open ? 'rotate-180' : ''"
      />
    </button>

    <div v-if="open" class="fixed inset-0 z-40" @click="open = false" />

    <div
      v-if="open"
      class="absolute top-full z-50 mt-1.5 max-h-80 overflow-hidden rounded-2xl border border-[var(--ui-line-strong)] bg-[#141824] p-1.5 text-xs shadow-2xl"
      :class="[menuWidthClass, align === 'right' ? 'right-0' : 'left-0']"
    >
      <div v-if="searchable" class="mb-1.5 flex items-center gap-1.5 rounded-xl border border-[var(--ui-line)] bg-[#0e111a] px-2.5 py-1">
        <Search :size="12" class="shrink-0 text-[var(--ui-text-muted)]" />
        <input
          ref="searchInputRef"
          v-model="query"
          type="text"
          :placeholder="searchPlaceholder"
          class="min-w-0 flex-1 bg-transparent text-xs text-[var(--ui-text)] outline-none placeholder:text-[var(--ui-text-muted)]"
        />
      </div>

      <div class="max-h-64 space-y-0.5 overflow-y-auto pr-0.5">
        <div v-if="!filteredOptions.length" class="px-3 py-4 text-center text-[11px] text-[var(--ui-text-muted)]">
          没有匹配项
        </div>
        <button
          v-for="opt in filteredOptions"
          :key="opt.value"
          type="button"
          class="flex w-full items-center gap-2 rounded-xl px-2.5 py-1.5 text-left transition"
          :class="
            opt.value === modelValue
              ? 'bg-[var(--ui-accent-soft)] text-[var(--ui-text)]'
              : 'text-[var(--ui-text-secondary)] hover:bg-[#1e2436] hover:text-[var(--ui-text)]'
          "
          @click="choose(opt)"
        >
          <FileText
            v-if="opt.iconKind === 'pdf'"
            :size="13.5"
            class="shrink-0 text-[var(--ui-danger)]"
          />
          <ImagePlus
            v-else-if="opt.iconKind === 'image'"
            :size="13.5"
            class="shrink-0 text-[var(--ui-accent)]"
          />
          <FileCode2
            v-else-if="opt.iconKind === 'html' || opt.iconKind === 'file'"
            :size="13.5"
            class="shrink-0 text-[var(--ui-accent)]"
          />
          <Bot
            v-else-if="opt.iconKind === 'dot'"
            :size="13.5"
            class="shrink-0 text-[var(--ui-accent)]"
          />
          <div class="min-w-0 flex-1">
            <div class="flex items-center gap-1.5">
              <span class="truncate font-medium">{{ opt.label }}</span>
              <span
                v-if="opt.badge"
                class="shrink-0 rounded bg-[#23293d] px-1 py-0.5 text-[9.5px] font-medium text-[var(--ui-text-muted)]"
              >
                {{ opt.badge }}
              </span>
            </div>
            <p v-if="opt.subtitle" class="truncate text-[10.5px] text-[var(--ui-text-muted)]">
              {{ opt.subtitle }}
            </p>
          </div>
          <Check
            v-if="opt.value === modelValue"
            :size="13"
            class="shrink-0 text-[var(--ui-accent)]"
          />
        </button>
      </div>
    </div>
  </div>
</template>
