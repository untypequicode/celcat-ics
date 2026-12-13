<script setup lang="ts">
import type { ResourceType } from "~/composables/useCelcatUrlParser";
import type { PickedResource } from "~/composables/useCalendarForm";

interface ResourceResult {
    id: string;
    label: string;
    dept: string | null;
}

const props = defineProps<{
    baseUrl: string;
    picked: PickedResource | null;
}>();

const resourceType = defineModel<ResourceType>("resourceType", { required: true });

const emit = defineEmits<{
    select: [PickedResource];
    clear: [];
    "open-paste": [];
}>();

const TYPES: { value: ResourceType; label: string; field: string; placeholder: string }[] = [
    { value: "group", label: "Groupe", field: "Ton groupe", placeholder: "Nom ou code du groupe" },
    { value: "room", label: "Salle", field: "Ta salle", placeholder: "Nom ou numéro de la salle" },
    { value: "module", label: "Matière", field: "Ta matière", placeholder: "Nom ou code de la matière" },
];
const current = computed(() => TYPES.find((t) => t.value === resourceType.value)!);

const config = useRuntimeConfig();
const apiBaseUrl = String(config.public.apiBaseUrl).replace(/\/$/, "");

const input = ref<HTMLInputElement>();
const query = ref("");
const results = ref<ResourceResult[]>([]);
const loading = ref(false);
const failed = ref(false);
const open = ref(false);
const active = ref(-1);
/** Dernière requête terminée : évite d'afficher « aucun résultat » avant la réponse. */
const settledFor = ref("");
const liveMessage = ref("");

let timer: ReturnType<typeof setTimeout> | undefined;
let controller: AbortController | undefined;
// Valeur posée par le code (choix, puce) : la prochaine observation de `query` ne relance pas de recherche.
let skipValue: string | null = null;
let skipTypeWatch = false;

const trimmed = computed(() => query.value.trim());
const showList = computed(() => open.value && results.value.length > 0);
const showEmpty = computed(
    () =>
        !props.picked &&
        !loading.value &&
        !failed.value &&
        trimmed.value.length >= 2 &&
        settledFor.value === trimmed.value &&
        results.value.length === 0,
);

async function search(q: string) {
    controller?.abort();
    const term = q.trim();
    if (term.length < 2) {
        results.value = [];
        loading.value = false;
        failed.value = false;
        open.value = false;
        liveMessage.value = "";
        return;
    }
    controller = new AbortController();
    loading.value = true;
    failed.value = false;
    try {
        const params = new URLSearchParams({
            resource_type: resourceType.value,
            q: term,
        });
        if (props.baseUrl.trim()) params.set("base_url", props.baseUrl.trim());
        const res = await fetch(`${apiBaseUrl}/resources?${params}`, {
            signal: controller.signal,
        });
        if (!res.ok) throw new Error(await res.text());
        const data = (await res.json()) as { results: ResourceResult[] };
        results.value = data.results;
        settledFor.value = term;
        active.value = data.results.length ? 0 : -1;
        open.value = data.results.length > 0;
        liveMessage.value = data.results.length
            ? `${data.results.length} ${data.results.length > 1 ? "résultats" : "résultat"}`
            : "Aucun résultat";
        loading.value = false;
    } catch (e) {
        if ((e as Error).name === "AbortError") return;
        results.value = [];
        failed.value = true;
        open.value = false;
        liveMessage.value = "Recherche indisponible";
        loading.value = false;
    }
}

watch(query, (value) => {
    const skip = skipValue === value;
    skipValue = null;
    if (skip) return;
    if (props.picked) emit("clear");
    clearTimeout(timer);
    if (value.trim().length < 2) {
        void search(value);
        return;
    }
    timer = setTimeout(() => search(value), 250);
});

// Une ressource choisie (ou collée depuis un lien) s'affiche dans le champ.
watch(
    () => props.picked,
    (p) => {
        if (p && p.label !== query.value) {
            skipValue = p.label;
            query.value = p.label;
        }
        if (p) {
            open.value = false;
            clearTimeout(timer);
            controller?.abort();
            loading.value = false;
        }
    },
);

watch(
    () => [resourceType.value, props.baseUrl],
    () => {
        if (skipTypeWatch) return;
        results.value = [];
        settledFor.value = "";
        if (!props.picked && trimmed.value.length >= 2) void search(query.value);
    },
);

function choose(item: ResourceResult) {
    skipValue = item.label;
    query.value = item.label;
    open.value = false;
    results.value = [];
    emit("select", { id: item.id, label: item.label, sub: item.dept });
}

function setActive(i: number) {
    if (!results.value.length) return;
    active.value = (i + results.value.length) % results.value.length;
    nextTick(() =>
        document.getElementById(`opt-${active.value}`)?.scrollIntoView({ block: "nearest" }),
    );
}

function onKeydown(e: KeyboardEvent) {
    if (e.key === "ArrowDown") {
        e.preventDefault();
        if (!showList.value) {
            if (results.value.length) open.value = true;
            else if (trimmed.value.length >= 2) void search(query.value);
        } else setActive(active.value + 1);
    } else if (e.key === "ArrowUp" && showList.value) {
        e.preventDefault();
        setActive(active.value - 1);
    } else if (e.key === "Home" && showList.value) {
        e.preventDefault();
        setActive(0);
    } else if (e.key === "End" && showList.value) {
        e.preventDefault();
        setActive(results.value.length - 1);
    } else if (e.key === "Enter" && showList.value && active.value >= 0) {
        e.preventDefault();
        choose(results.value[active.value]!);
    } else if (e.key === "Escape") {
        if (showList.value) {
            e.preventDefault();
            open.value = false;
        } else if (query.value) {
            e.preventDefault();
            clearAll();
        }
    }
}

function onBlur() {
    setTimeout(() => {
        if (document.activeElement !== input.value) open.value = false;
    }, 120);
}

function onFocus() {
    if (!props.picked && results.value.length) open.value = true;
}

function clearAll() {
    clearTimeout(timer);
    controller?.abort();
    if (props.picked) emit("clear");
    skipValue = "";
    query.value = "";
    results.value = [];
    open.value = false;
    loading.value = false;
    failed.value = false;
    liveMessage.value = "";
    input.value?.focus();
}

/** Choisit directement une ressource connue (récente ou suggérée), comme dans la liste de résultats. */
async function choosePreset(type: ResourceType, item: { id: string; label: string; sub: string | null }) {
    clearTimeout(timer);
    controller?.abort();
    loading.value = false;
    if (resourceType.value !== type) {
        skipTypeWatch = true;
        resourceType.value = type;
        await nextTick();
        skipTypeWatch = false;
    }
    skipValue = item.label;
    query.value = item.label;
    open.value = false;
    results.value = [];
    emit("select", { id: item.id, label: item.label, sub: item.sub });
}

function onType() {
    if (props.picked) emit("clear");
}

function focusInput() {
    input.value?.focus();
}

function reset() {
    clearAll();
}

defineExpose({ choosePreset, focusInput, reset, query });

/** Découpe un libellé pour mettre en gras la partie qui correspond à la saisie. */
function parts(label: string): { text: string; hit: boolean }[] {
    const term = trimmed.value.toLowerCase();
    const i = term ? label.toLowerCase().indexOf(term) : -1;
    if (i < 0) return [{ text: label, hit: false }];
    return [
        { text: label.slice(0, i), hit: false },
        { text: label.slice(i, i + term.length), hit: true },
        { text: label.slice(i + term.length), hit: false },
    ].filter((p) => p.text);
}

onBeforeUnmount(() => {
    clearTimeout(timer);
    controller?.abort();
});
</script>

<template>
    <div id="field">
        <div class="field-top">
            <label class="lbl" for="q">{{ current.field }}</label>
            <fieldset>
                <legend class="sr">Type de recherche</legend>
                <div class="seg seg-s">
                    <label v-for="t in TYPES" :key="t.value">
                        <input
                            v-model="resourceType"
                            type="radio"
                            name="resource-type"
                            :value="t.value"
                            @change="onType"
                        />
                        <span>{{ t.label }}</span>
                    </label>
                </div>
            </fieldset>
        </div>

        <div class="search" :class="{ 'has-value': query.length > 0 }">
            <UiIcon class="mag" name="search" :size="22" />
            <input
                id="q"
                ref="input"
                v-model="query"
                type="text"
                role="combobox"
                aria-autocomplete="list"
                aria-controls="resource-list"
                aria-describedby="q-help"
                :aria-expanded="showList ? 'true' : 'false'"
                :aria-activedescendant="showList && active >= 0 ? `opt-${active}` : undefined"
                autocomplete="off"
                autocapitalize="off"
                spellcheck="false"
                enterkeyhint="search"
                :placeholder="current.placeholder"
                @keydown="onKeydown"
                @focus="onFocus"
                @blur="onBlur"
            />
            <span v-if="loading" class="spin" aria-hidden="true">
                <UiIcon name="loader" :size="20" />
            </span>
            <button
                v-if="query.length > 0"
                class="clear"
                type="button"
                aria-label="Effacer la recherche"
                @click="clearAll"
            >
                <UiIcon name="close" :size="18" />
            </button>
        </div>
        <p id="q-help" class="sr">
            Tape au moins deux lettres, puis utilise les flèches haut et bas et Entrée pour
            choisir.
        </p>

        <ul
            v-show="showList"
            id="resource-list"
            class="listbox"
            role="listbox"
            :aria-label="`Résultats : ${current.label.toLowerCase()}`"
        >
            <li
                v-for="(item, i) in results"
                :id="`opt-${i}`"
                :key="item.id"
                class="opt"
                role="option"
                :aria-selected="i === active ? 'true' : 'false'"
                @mousedown.prevent
                @mousemove="active = i"
                @click="choose(item)"
            >
                <span class="n"
                    ><template v-for="(p, k) in parts(item.label)" :key="k"
                        ><b v-if="p.hit">{{ p.text }}</b
                        ><template v-else>{{ p.text }}</template></template
                    ></span
                >
                <span v-if="item.dept" class="s">{{ item.dept }}</span>
            </li>
        </ul>

        <p v-if="showEmpty" class="empty">
            Aucun résultat pour « {{ trimmed }} ». Essaie une partie du code ou du nom, ou
            <button type="button" class="textbtn" @click="emit('open-paste')">
                colle un lien Celcat</button
            >.
        </p>
        <p v-else-if="failed" class="empty" role="alert">
            La recherche ne répond pas. Réessaie dans un instant, ou
            <button type="button" class="textbtn" @click="emit('open-paste')">
                colle un lien Celcat</button
            >.
        </p>
        <p class="sr" role="status" aria-live="polite">{{ liveMessage }}</p>
    </div>
</template>
