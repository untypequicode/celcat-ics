<script setup lang="ts">
import type { ResourceType } from "~/composables/useCelcatUrlParser";

interface ResourceResult {
    id: string;
    label: string;
    dept: string | null;
}

const props = defineProps<{
    label: string;
    resourceType: ResourceType;
    baseUrl: string;
}>();

const model = defineModel<string>({ required: true });

const config = useRuntimeConfig();
const apiBaseUrl = String(config.public.apiBaseUrl).replace(/\/$/, "");

const results = ref<ResourceResult[]>([]);
const loading = ref(false);
const error = ref("");
const open = ref(false);
const highlighted = ref(-1);

let timer: ReturnType<typeof setTimeout> | undefined;
let controller: AbortController | undefined;
// Évite de relancer une recherche quand la valeur vient d'une suggestion choisie.
let skipNext = false;

async function search(query: string) {
    controller?.abort();
    if (query.trim().length < 2) {
        results.value = [];
        loading.value = false;
        return;
    }
    controller = new AbortController();
    loading.value = true;
    error.value = "";
    try {
        const params = new URLSearchParams({
            resource_type: props.resourceType,
            q: query.trim(),
        });
        if (props.baseUrl.trim()) params.set("base_url", props.baseUrl.trim());
        const res = await fetch(`${apiBaseUrl}/resources?${params}`, {
            signal: controller.signal,
        });
        if (!res.ok) throw new Error(await res.text());
        const data = (await res.json()) as { results: ResourceResult[] };
        results.value = data.results;
        highlighted.value = -1;
        open.value = true;
    } catch (e) {
        if ((e as Error).name === "AbortError") return;
        results.value = [];
        error.value = "Recherche indisponible, tu peux saisir l'identifiant exact.";
    } finally {
        loading.value = false;
    }
}

watch(model, (value) => {
    if (skipNext) {
        skipNext = false;
        return;
    }
    clearTimeout(timer);
    timer = setTimeout(() => search(value), 250);
});

watch(
    () => [props.resourceType, props.baseUrl],
    () => {
        results.value = [];
        if (model.value.trim().length >= 2) search(model.value);
    },
);

function select(item: ResourceResult) {
    skipNext = true;
    // L'identifiant exact (espaces finaux compris) est indispensable pour Celcat.
    model.value = item.id;
    open.value = false;
    results.value = [];
}

function onKeydown(e: KeyboardEvent) {
    if (!open.value || !results.value.length) return;
    if (e.key === "ArrowDown") {
        e.preventDefault();
        highlighted.value = (highlighted.value + 1) % results.value.length;
    } else if (e.key === "ArrowUp") {
        e.preventDefault();
        highlighted.value =
            (highlighted.value - 1 + results.value.length) % results.value.length;
    } else if (e.key === "Enter" && highlighted.value >= 0) {
        e.preventDefault();
        select(results.value[highlighted.value]!);
    } else if (e.key === "Escape") {
        open.value = false;
    }
}

function onBlur() {
    // Laisse le temps au clic sur une suggestion d'être pris en compte.
    setTimeout(() => (open.value = false), 150);
}

onBeforeUnmount(() => {
    clearTimeout(timer);
    controller?.abort();
});
</script>

<template>
    <div class="relative">
        <label class="block">
            <span
                class="mb-2 block font-mono text-[11px] uppercase tracking-[0.25em] text-mist dark:text-smoke"
            >
                {{ label }}
            </span>
            <span class="group relative flex bg-ink/[0.04] dark:bg-paper/[0.06]">
                <span
                    class="absolute inset-y-0 left-0 w-[3px] bg-transparent transition-colors group-focus-within:bg-signal"
                />
                <input
                    v-model="model"
                    type="text"
                    autocomplete="off"
                    role="combobox"
                    :aria-expanded="open && results.length > 0"
                    placeholder="Tape au moins 2 caractères, ex : OSIA"
                    class="w-full bg-transparent px-4 py-3 text-sm outline-none placeholder:text-mist/60 dark:placeholder:text-smoke/50"
                    @keydown="onKeydown"
                    @focus="open = results.length > 0"
                    @blur="onBlur"
                />
                <span
                    v-if="loading"
                    class="flex items-center pr-4 font-mono text-[11px] text-mist dark:text-smoke"
                    >…</span
                >
            </span>
        </label>

        <ul
            v-if="open && results.length"
            role="listbox"
            class="absolute z-10 mt-1 max-h-72 w-full overflow-y-auto bg-paper shadow-lg ring-1 ring-ink/10 dark:bg-graphite dark:ring-paper/10"
        >
            <li
                v-for="(item, index) in results"
                :key="item.id"
                role="option"
                :aria-selected="index === highlighted"
                :class="[
                    'cursor-pointer px-4 py-2 text-sm',
                    index === highlighted
                        ? 'bg-signal text-paper'
                        : 'hover:bg-ink/[0.06] dark:hover:bg-paper/[0.08]',
                ]"
                @mousedown.prevent="select(item)"
            >
                {{ item.label }}
                <span
                    v-if="item.dept"
                    :class="[
                        'block text-[11px]',
                        index === highlighted ? 'text-paper/80' : 'text-mist dark:text-smoke',
                    ]"
                    >{{ item.dept }}</span
                >
            </li>
        </ul>
        <p
            v-else-if="open && !loading && model.trim().length >= 2 && !error"
            class="mt-2 text-xs text-mist dark:text-smoke"
        >
            Aucun résultat.
        </p>
        <p v-if="error" class="mt-2 text-xs text-signal">{{ error }}</p>
    </div>
</template>
