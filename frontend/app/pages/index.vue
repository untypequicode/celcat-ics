<script setup lang="ts">
import { HOME_PAGE } from "#shared/utils/pages";
import { FAQ } from "~/utils/faq";
import { addDays, todayParis, type Ymd } from "~/utils/dates";
import type { ResourceType } from "~/composables/useCelcatUrlParser";
import type { PickedResource } from "~/composables/useCalendarForm";
import type { QuickPick } from "~/composables/useQuickPicks";

const {
    celcatUrl,
    baseUrl,
    resourceType,
    detected,
    picked,
    pick,
    unpick,
    start,
    end,
    rolling,
    pastDays,
    futureDays,
    calendarName,
    cookie,
    tokenState,
    tokenError,
    pasteError,
    daysError,
    datesError,
    generatedUrl,
    previewUrl,
    copied,
    copyFailed,
    copyLink,
    useCustomColors,
    customColors,
} = useCalendarForm();

const { recents, suggestions, remember, clearRecents } = useQuickPicks(baseUrl, resourceType);

useSiteSeo({
    path: HOME_PAGE.path,
    title: HOME_PAGE.title,
    description: HOME_PAGE.description,
    dateModified: HOME_PAGE.lastmod,
    home: true,
    faq: FAQ,
});

const searchRef = ref<{
    choosePreset: (t: ResourceType, item: { id: string; label: string; sub: string | null }) => Promise<void>;
    reset: () => void;
}>();
const moreRef = ref<{ focusPaste: () => void }>();
const heroEl = ref<HTMLElement>();
const cardEl = ref<HTMLElement>();
const moreEl = ref<HTMLElement>();

const moreOpen = ref(false);
const desk = ref(false);
const reduce = ref(false);
/** La carte (et l'aperçu) existent dès le premier choix ; elles restent ensuite montées pour pouvoir se replier. */
const cardMounted = ref(false);
const cardOpen = ref(false);
const pvWish = ref(false);
const userPv = ref<boolean | null>(null);
const lastPicked = ref(picked.value);
const announce = ref("");

const pvOpen = computed(() => cardOpen.value && pvWish.value);

// ---- Glissement de la colonne (FLIP), coupé en mouvement réduit ----
async function flip(change: () => void) {
    const hero = heroEl.value;
    const first = hero?.getBoundingClientRect().left ?? 0;
    change();
    await nextTick();
    if (!hero || reduce.value || !desk.value) return;
    const dx = first - hero.getBoundingClientRect().left;
    if (!dx) return;
    const zones = [heroEl.value, cardEl.value, moreEl.value].filter(Boolean) as HTMLElement[];
    for (const z of zones) {
        z.style.transition = "none";
        z.style.transform = `translateX(${dx}px)`;
    }
    void hero.offsetWidth;
    for (const z of zones) {
        z.style.transition = "transform .5s var(--ease)";
        z.style.transform = "";
    }
    setTimeout(() => zones.forEach((z) => (z.style.transition = "")), 560);
}

watch(picked, async (p) => {
    if (p) {
        lastPicked.value = p;
        announce.value = `${p.label} sélectionné. Ton lien est prêt.`;
        if (!cardMounted.value) {
            cardMounted.value = true;
            await nextTick();
            await new Promise((r) => requestAnimationFrame(() => r(null)));
        }
        const want = userPv.value ?? desk.value;
        await flip(() => {
            cardOpen.value = true;
            pvWish.value = want;
        });
        if (!desk.value) {
            setTimeout(
                () =>
                    document
                        .getElementById("card")
                        ?.scrollIntoView({ behavior: reduce.value ? "auto" : "smooth", block: "start" }),
                120,
            );
        }
    } else if (cardOpen.value) {
        announce.value = "";
        await flip(() => (cardOpen.value = false));
    }
});

function togglePreview() {
    const open = !pvOpen.value;
    userPv.value = open;
    void flip(() => (pvWish.value = open));
    if (open && !desk.value) {
        setTimeout(
            () =>
                document
                    .getElementById("pv")
                    ?.scrollIntoView({ behavior: reduce.value ? "auto" : "smooth", block: "start" }),
            80,
        );
    }
}

async function hidePreview() {
    userPv.value = false;
    await flip(() => (pvWish.value = false));
    document.getElementById("pv-tog")?.focus();
}

/** Choix dans la recherche : retenu dans les récents de l'instance. */
function onSelect(p: PickedResource) {
    pick(p);
    remember({ type: resourceType.value, id: p.id, label: p.label, sub: p.sub });
}

function pickQuick(q: QuickPick) {
    void searchRef.value?.choosePreset(q.type, q);
}

function changeResource() {
    searchRef.value?.reset();
    window.scrollTo({ top: 0, behavior: reduce.value ? "auto" : "smooth" });
}

function openPaste() {
    moreRef.value?.focusPaste();
}

onMounted(() => {
    const mq = window.matchMedia("(min-width: 1024px)");
    const rm = window.matchMedia("(prefers-reduced-motion: reduce)");
    desk.value = mq.matches;
    reduce.value = rm.matches;
    mq.addEventListener("change", (e) => {
        desk.value = e.matches;
        if (cardOpen.value && userPv.value === null) pvWish.value = e.matches;
    });
    rm.addEventListener("change", (e) => (reduce.value = e.matches));
});

// ---- Bornes de l'aperçu (période demandée) ----
const bounds = computed<{ from: Ymd; to: Ymd }>(() => {
    const today = todayParis();
    if (rolling.value) {
        const past = Number.isFinite(pastDays.value) ? pastDays.value : 14;
        const future = Number.isFinite(futureDays.value) ? futureDays.value : 120;
        return { from: addDays(today, -past), to: addDays(today, future) };
    }
    return { from: start.value || today, to: end.value || today };
});

const detectedHost = computed(() => {
    if (!detected.value) return null;
    try {
        return new URL(detected.value.baseUrl).host;
    } catch {
        return null;
    }
});
</script>

<template>
    <div>
        <div
            class="layout"
            :class="{ has: cardOpen, 'pv-open': pvOpen }"
        >
            <!-- Contexte + grand champ -->
            <div ref="heroEl" class="z-hero">
                <h1 class="hero-h">
                    Ton emploi du temps Celcat
                    <em>dans Google Agenda, Apple ou Outlook</em>
                </h1>
                <div class="hx" :inert="cardOpen ? true : undefined">
                    <div class="hi">
                        <p class="lead">
                            Cherche ton groupe : ton emploi du temps Celcat devient un
                            abonnement qui se met à jour tout seul. Tu vois ta semaine avant de
                            l'ajouter.
                        </p>
                        <ul class="marks" aria-label="En bref">
                            <li>Gratuit</li>
                            <li>Sans compte</li>
                            <li>Mis à jour tout seul</li>
                        </ul>
                    </div>
                </div>

                <div class="hx" :inert="cardOpen ? true : undefined">
                    <div class="hi">
                        <FormInstancePicker v-model:base-url="baseUrl" />
                    </div>
                </div>

                <FormResourceSearch
                    ref="searchRef"
                    v-model:resource-type="resourceType"
                    :base-url="baseUrl"
                    :picked="picked"
                    @select="onSelect"
                    @clear="unpick"
                    @open-paste="openPaste"
                />

                <div class="hx" :inert="cardOpen ? true : undefined">
                    <div class="hi">
                        <FormQuickPicks
                            v-if="recents.length"
                            label="Récemment"
                            :items="recents"
                            clearable
                            @pick="pickQuick"
                            @clear="clearRecents"
                        />
                        <FormQuickPicks
                            v-else
                            label="Par exemple"
                            :items="suggestions"
                            @pick="pickQuick"
                        />
                        <p class="unofficial">
                            Projet étudiant non officiel, sans lien avec l'université ni avec
                            l'éditeur de Celcat.
                        </p>
                    </div>
                </div>
                <p class="sr" role="status" aria-live="polite">{{ announce }}</p>
            </div>

            <!-- Carte de résultat -->
            <div ref="cardEl" class="z-card">
                <div class="reveal" :class="{ open: cardOpen }" :inert="cardOpen ? undefined : true">
                    <div class="inner">
                        <ResultCard
                            v-if="cardMounted"
                            v-model:rolling="rolling"
                            v-model:start="start"
                            v-model:end="end"
                            :picked="lastPicked"
                            :url="generatedUrl"
                            :feed-url="previewUrl"
                            :calendar-name="calendarName"
                            :dates-error="datesError"
                            :copied="copied"
                            :copy-failed="copyFailed"
                            :pv-open="pvOpen"
                            :desk="desk"
                            @change="changeResource"
                            @copy="copyLink"
                            @toggle-preview="togglePreview"
                        />
                    </div>
                </div>
            </div>

            <!-- Aperçu de la semaine -->
            <div class="z-pv">
                <div class="reveal pv-r" :class="{ open: pvOpen }" :inert="pvOpen ? undefined : true">
                    <div class="inner">
                        <WeekPreview
                            v-if="cardMounted"
                            :url="previewUrl"
                            :from="bounds.from"
                            :to="bounds.to"
                            :colors="customColors"
                            :open="pvOpen"
                            @hide="hidePreview"
                        />
                    </div>
                </div>
            </div>

            <!-- Plus d'options -->
            <div ref="moreEl" class="z-more">
                <FormMoreOptions
                    ref="moreRef"
                    v-model:open="moreOpen"
                    v-model:celcat-url="celcatUrl"
                    v-model:calendar-name="calendarName"
                    v-model:cookie="cookie"
                    v-model:past-days="pastDays"
                    v-model:future-days="futureDays"
                    v-model:colors-enabled="useCustomColors"
                    v-model:colors="customColors"
                    :rolling="rolling"
                    :placeholder-name="`Par défaut : ${picked?.label ?? 'le nom de ta recherche'}`"
                    :detected-host="detectedHost"
                    :paste-error="pasteError"
                    :days-error="daysError"
                    :token-state="tokenState"
                    :token-error="tokenError"
                />
            </div>
        </div>

        <div class="page">
            <HomeHowTo />
            <HomeFaqList />
            <section class="sec" aria-labelledby="h-guides">
                <h2 id="h-guides">Guides <em>pas à pas</em></h2>
                <LayoutSiteGuideLinks detailed />
            </section>
        </div>
    </div>
</template>
