<script setup lang="ts">
import type { PickedResource } from "~/composables/useCalendarForm";
import { formatNext } from "~/utils/dates";

const props = defineProps<{
    picked: PickedResource | null;
    /** Lien d'abonnement complet (vide si le formulaire est invalide). */
    url: string;
    /** Lien utilisé pour lire les cours (sans couleurs, partage le cache de l'aperçu). */
    feedUrl: string;
    calendarName: string;
    datesError: string;
    copied: boolean;
    copyFailed: boolean;
    pvOpen: boolean;
    desk: boolean;
}>();

const rolling = defineModel<boolean>("rolling", { required: true });
const start = defineModel<string>("start", { required: true });
const end = defineModel<string>("end", { required: true });

const emit = defineEmits<{
    change: [];
    copy: [];
    "toggle-preview": [];
}>();

// Apple d'abord sur iOS/macOS, Google ailleurs. Valeur par défaut stable pour
// le rendu serveur ; l'ajustement a lieu côté client uniquement.
const isApple = ref(false);
onMounted(() => {
    isApple.value = /iPhone|iPad|iPod|Macintosh|Mac OS X/.test(navigator.userAgent);
});

const ok = computed(() => !!props.url);

const links = computed(() => {
    const url = props.url;
    const enc = encodeURIComponent(url);
    const name = encodeURIComponent(props.calendarName || props.picked?.label || "Celcat");
    return {
        google: {
            label: "Google Agenda",
            href: `https://calendar.google.com/calendar/render?cid=${enc}`,
            external: true,
        },
        apple: {
            label: "Apple Calendrier",
            href: url.replace(/^https?:\/\//, "webcal://"),
            external: false,
        },
        outlook: {
            label: "Outlook",
            href: `https://outlook.live.com/calendar/0/addfromweb?url=${enc}&name=${name}`,
            external: true,
        },
    };
});
const primary = computed(() => (isApple.value ? links.value.apple : links.value.google));
const others = computed(() =>
    isApple.value
        ? [links.value.google, links.value.outlook]
        : [links.value.apple, links.value.outlook],
);

// ---- Vérifier ----
type Check =
    | { state: "idle" }
    | { state: "loading" }
    | {
          state: "done";
          courses: number;
          allDay: number;
          next: string | null;
          stale: boolean;
          ageMinutes: number;
      }
    | { state: "error"; message: string };

const check = ref<Check>({ state: "idle" });
let checkToken = 0;

watch(
    () => props.feedUrl,
    () => {
        checkToken++;
        check.value = { state: "idle" };
    },
);

async function verify() {
    if (!props.feedUrl) return;
    const token = ++checkToken;
    check.value = { state: "loading" };
    try {
        const feed = await loadIcsFeed(props.feedUrl, true);
        if (token !== checkToken) return;
        const timed = feed.events.filter((e) => !e.allDay);
        const now = Date.now();
        const next = timed.find((e) => e.startMs > now);
        check.value = {
            state: "done",
            courses: timed.length,
            allDay: feed.events.length - timed.length,
            next: next ? formatNext(next.startMs) : null,
            stale: feed.stale,
            ageMinutes: feed.ageMinutes,
        };
    } catch (e) {
        if (token !== checkToken) return;
        check.value = { state: "error", message: (e as Error).message };
    }
}

const copyMessage = computed(() => {
    if (props.copied) return "Lien copié dans le presse-papiers.";
    if (props.copyFailed) return "Copie impossible ici : sélectionne le lien ci-dessous.";
    return "";
});
</script>

<template>
    <div class="card-wrap">
        <div id="card" class="card" tabindex="-1" aria-labelledby="picked-name">
            <div class="picked">
                <div>
                    <h2 id="picked-name">{{ picked?.label }}</h2>
                    <p v-if="picked?.sub">{{ picked.sub }}</p>
                </div>
                <button type="button" class="textbtn" @click="emit('change')">Changer</button>
            </div>

            <fieldset>
                <legend class="lbl-s">Période</legend>
                <div class="seg">
                    <label>
                        <input v-model="rolling" type="radio" name="period" :value="true" />
                        <span>Glissante<em class="reco">Conseillé</em></span>
                    </label>
                    <label>
                        <input v-model="rolling" type="radio" name="period" :value="false" />
                        <span>Dates précises</span>
                    </label>
                </div>
                <p class="per-note">
                    <template v-if="rolling">
                        La période glisse chaque jour, ton agenda reste à jour sans
                        regénérer le lien.
                    </template>
                    <template v-else>
                        Dates figées : après la fin, ton agenda ne recevra plus de nouveaux
                        cours.
                    </template>
                </p>
                <div v-if="!rolling" class="dates">
                    <div>
                        <label class="lbl-s" for="d1">Du</label>
                        <input
                            id="d1"
                            v-model="start"
                            class="in mono"
                            type="date"
                            :aria-invalid="datesError ? 'true' : 'false'"
                            :aria-describedby="datesError ? 'd-err' : undefined"
                        />
                    </div>
                    <div>
                        <label class="lbl-s" for="d2">Au</label>
                        <input
                            id="d2"
                            v-model="end"
                            class="in mono"
                            type="date"
                            :aria-invalid="datesError ? 'true' : 'false'"
                            :aria-describedby="datesError ? 'd-err' : undefined"
                        />
                    </div>
                    <p v-if="datesError" id="d-err" class="err dates-err">
                        <UiIcon name="alert" :size="16" />
                        <span>{{ datesError }}</span>
                    </p>
                </div>
            </fieldset>

            <div class="actions">
                <a
                    class="btn btn-cta"
                    :href="ok ? primary.href : undefined"
                    :aria-disabled="ok ? 'false' : 'true'"
                    :target="ok && primary.external ? '_blank' : undefined"
                    :rel="primary.external ? 'noopener' : undefined"
                >
                    <UiIcon name="calendar-plus" :size="24" />
                    <span class="two">
                        <b>Ajouter à mon agenda</b>
                        <small>dans {{ primary.label }}</small>
                    </span>
                </a>
                <p class="alt" :aria-disabled="ok ? 'false' : 'true'">
                    Ou dans
                    <a
                        v-for="o in others"
                        :key="o.label"
                        :href="ok ? o.href : undefined"
                        :target="ok && o.external ? '_blank' : undefined"
                        :rel="o.external ? 'noopener' : undefined"
                        >{{ o.label }}</a
                    >
                </p>
                <button type="button" class="btn" :disabled="!ok" @click="emit('copy')">
                    <UiIcon :name="copied ? 'check' : 'copy'" :size="20" />
                    {{ copied ? "Lien copié" : "Copier le lien" }}
                </button>
                <button
                    type="button"
                    id="pv-tog"
                    class="btn pv-tog"
                    :disabled="!ok && !pvOpen"
                    :aria-expanded="pvOpen ? 'true' : 'false'"
                    aria-controls="pv"
                    @click="emit('toggle-preview')"
                >
                    <UiIcon name="week" :size="20" />
                    {{ pvOpen ? "Masquer ma semaine" : "Voir ma semaine" }}
                </button>
            </div>
            <p class="copy-note" role="status" aria-live="polite">{{ copyMessage }}</p>

            <div class="verify">
                <button
                    type="button"
                    class="textbtn"
                    :disabled="!ok || check.state === 'loading'"
                    @click="verify"
                >
                    Vérifier
                </button>
                <p
                    class="vres"
                    :class="{
                        ok: check.state === 'done' && check.courses > 0,
                        bad: check.state === 'error',
                    }"
                    role="status"
                    aria-live="polite"
                >
                    <template v-if="check.state === 'idle'">
                        Compte les cours trouvés avant de t'abonner.
                    </template>
                    <template v-else-if="check.state === 'loading'">Vérification…</template>
                    <template v-else-if="check.state === 'error'">
                        <UiIcon class="ic" name="alert" :size="18" />{{ check.message }}
                    </template>
                    <template v-else>
                        <template v-if="check.courses > 0">
                            <UiIcon class="ic" name="check" :size="18" /><strong
                                >{{ check.courses }} cours</strong
                            >
                            trouvés sur la période<template v-if="check.allDay">
                                (+ {{ check.allDay }} journée{{ check.allDay > 1 ? "s" : "" }}
                                de vacances ou d'événement)</template
                            >.
                            <span v-if="check.next" class="sub">Prochain cours : {{ check.next }}</span>
                        </template>
                        <template v-else>
                            <UiIcon class="ic" name="alert" :size="18" />Aucun cours sur cette
                            période. Vérifie l'identifiant : Celcat ne signale pas les
                            ressources inconnues.
                        </template>
                        <span v-if="check.stale" class="warn">
                            Celcat ne répond pas : données de secours datant d'environ
                            {{ check.ageMinutes }} min.
                        </span>
                    </template>
                </p>
            </div>
            <p v-if="url" class="url" :title="url">{{ url }}</p>
        </div>
    </div>
</template>
