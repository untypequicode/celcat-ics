<script setup lang="ts">
import {
    addDays,
    dayLong,
    dayNumber,
    hhmm,
    mondayOf,
    todayParis,
    weekLabel,
    weekday,
    weekdayShort,
    type Ymd,
} from "~/utils/dates";
import type { IcsEvent } from "~/utils/ics";
import { colorForType, readableOn, type ColorRow } from "~/utils/courseColors";
import type { IcsFeed } from "~/composables/useIcsFeed";

const props = defineProps<{
    /** Lien ICS à lire (même requête que « Vérifier »). */
    url: string;
    /** Bornes de la période demandée (AAAA-MM-JJ) : limitent la navigation. */
    from: Ymd;
    to: Ymd;
    colors: ColorRow[];
    /** L'aperçu est visible : on ne lit l'ICS que dans ce cas. */
    open: boolean;
}>();

const emit = defineEmits<{ hide: [] }>();

type Status = "idle" | "loading" | "ready" | "error";
const status = ref<Status>("idle");
const feed = shallowRef<IcsFeed | null>(null);
const errorMsg = ref("");
const weekStart = ref<Ymd>(mondayOf(todayParis()));
const dayIdx = ref(0);
/** Animation d'apparition des cours : une seule fois, à l'arrivée des données. */
const animate = ref(false);

let token = 0;
let loadedUrl = "";
let animTimer: ReturnType<typeof setTimeout> | undefined;

const events = computed(() => feed.value?.events ?? []);

// ---- Bornes de navigation ----
const firstMonday = computed(() => {
    const days = [props.from, ...events.value.map((e) => e.day)].sort();
    return mondayOf(days[0]!);
});
const lastMonday = computed(() => {
    const days = [props.to, ...events.value.map((e) => e.lastDay)].sort();
    return mondayOf(days[days.length - 1]!);
});
const clampWeek = (w: Ymd) =>
    w < firstMonday.value ? firstMonday.value : w > lastMonday.value ? lastMonday.value : w;

function hasEventsOn(from: Ymd, to: Ymd): boolean {
    return events.value.some((e) => e.lastDay >= from && e.day <= to);
}

function initialWeek(): Ymd {
    const today = todayParis();
    let w = mondayOf(today);
    // Le week-end, on montre la semaine suivante, sauf s'il y a cours ce week-end.
    if (weekday(today) >= 5 && !hasEventsOn(addDays(w, 5), addDays(w, 6))) w = addDays(w, 7);
    return clampWeek(w);
}

async function load(force = false, reset = true) {
    if (!props.url) {
        status.value = "idle";
        return;
    }
    const t = ++token;
    const url = props.url;
    const cached = !force && hasFreshIcsFeed(url);
    if (!cached) status.value = "loading";
    errorMsg.value = "";
    try {
        const f = await loadIcsFeed(url, force);
        if (t !== token) return;
        feed.value = f;
        loadedUrl = url;
        if (reset) {
            weekStart.value = initialWeek();
            dayIdx.value = todayIndex.value >= 0 ? todayIndex.value : 0;
        }
        status.value = "ready";
        if (!cached) {
            animate.value = true;
            clearTimeout(animTimer);
            animTimer = setTimeout(() => (animate.value = false), 1600);
        }
        await nextTick();
        goDay(dayIdx.value, true);
    } catch (e) {
        if (t !== token) return;
        status.value = "error";
        errorMsg.value = (e as Error).message;
    }
}

watch(
    () => [props.url, props.open] as const,
    ([url, open]) => {
        if (!open || !url) return;
        if (url === loadedUrl && status.value === "ready") return;
        void load(false, true);
    },
    { immediate: true },
);
watch(
    () => props.url,
    (url) => {
        if (!url) status.value = "idle";
    },
);

// ---- Semaine affichée ----
const today = computed(() => todayParis());
const weekDays = computed(() => {
    // Lundi → vendredi ; samedi et dimanche seulement s'ils ont des cours.
    let n = 5;
    for (const e of events.value) {
        if (e.lastDay < weekStart.value || e.day > addDays(weekStart.value, 6)) continue;
        for (let k = 5; k < 7; k++) {
            const d = addDays(weekStart.value, k);
            if (e.day <= d && e.lastDay >= d) n = Math.max(n, k + 1);
        }
    }
    return Array.from({ length: n }, (_, i) => addDays(weekStart.value, i));
});
const todayIndex = computed(() => weekDays.value.indexOf(today.value));

interface Placed {
    /** Un cours, ou un regroupement « +N cours » quand `more` est rempli. */
    ev: IcsEvent | null;
    more: IcsEvent[];
    startMin: number;
    endMin: number;
    col: number;
    cols: number;
    i: number;
    key: string;
}

/**
 * Au-delà de deux cours en parallèle, les colonnes deviennent trop étroites pour être lues
 * (sous-groupes de TD, options…). On garde la première colonne et on regroupe le reste,
 * par plage horaire continue, dans un bloc « +N cours » qui ouvre la liste.
 */
const MAX_COLS = 2;

function single(ev: IcsEvent, col: number, cols: number): Placed {
    return { ev, more: [], startMin: ev.startMin, endMin: ev.endMin, col, cols, i: 0, key: ev.uid + ev.startMs };
}

/** Répartit en colonnes les cours qui se chevauchent. */
function layoutDay(list: IcsEvent[]): Placed[] {
    const sorted = [...list].sort((a, b) => a.startMin - b.startMin || b.endMin - a.endMin);
    const out: Placed[] = [];
    let cluster: { ev: IcsEvent; col: number }[] = [];
    let colEnds: number[] = [];
    let clusterEnd = -1;
    const flush = () => {
        const cols = colEnds.length || 1;
        if (cols <= MAX_COLS) {
            for (const c of cluster) out.push(single(c.ev, c.col, cols));
        } else {
            for (const c of cluster) if (c.col === 0) out.push(single(c.ev, 0, MAX_COLS));
            const hidden = cluster.filter((c) => c.col > 0).map((c) => c.ev);
            let seg: IcsEvent[] = [];
            let segStart = 0;
            let segEnd = -1;
            const push = () => {
                if (!seg.length) return;
                // Un seul cours caché : il tient dans la colonne, inutile de le regrouper.
                if (seg.length === 1) {
                    out.push(single(seg[0]!, MAX_COLS - 1, MAX_COLS));
                    seg = [];
                    return;
                }
                out.push({ ev: null, more: seg, startMin: segStart, endMin: segEnd, col: MAX_COLS - 1, cols: MAX_COLS, i: 0, key: `more-${seg[0]!.uid}${segStart}` });
                seg = [];
            };
            for (const ev of hidden) {
                if (seg.length && ev.startMin >= segEnd) push();
                if (!seg.length) {
                    segStart = ev.startMin;
                    segEnd = ev.endMin;
                }
                seg.push(ev);
                segEnd = Math.max(segEnd, ev.endMin);
            }
            push();
        }
        cluster = [];
        colEnds = [];
        clusterEnd = -1;
    };
    for (const ev of sorted) {
        if (cluster.length && ev.startMin >= clusterEnd) flush();
        let col = colEnds.findIndex((end) => end <= ev.startMin);
        if (col < 0) col = colEnds.length;
        colEnds[col] = ev.endMin;
        cluster.push({ ev, col });
        clusterEnd = Math.max(clusterEnd, ev.endMin);
    }
    flush();
    return out;
}

const week = computed(() => {
    const days = weekDays.value;
    const timed = events.value.filter((e) => !e.allDay);
    const inWeek = timed.filter((e) => e.day >= days[0]! && e.day <= days[days.length - 1]!);
    const gs = Math.min(8, inWeek.length ? Math.floor(Math.min(...inWeek.map((e) => e.startMin)) / 60) : 8);
    const ge = Math.max(19, inWeek.length ? Math.ceil(Math.max(...inWeek.map((e) => e.endMin)) / 60) : 19);
    let i = 0;
    const cols = days.map((d) => {
        const allDay = events.value.filter((e) => e.allDay && e.day <= d && e.lastDay >= d);
        const placed = layoutDay(timed.filter((e) => e.day === d)).map((p) => ({ ...p, i: i++ }));
        return { day: d, allDay, placed };
    });
    const adRows = Math.max(0, ...cols.map((c) => c.allDay.length));
    const count = cols.reduce((n, c) => n + c.placed.length + c.allDay.length, 0);
    return { cols, gs, rows: ge - gs, adRows, count };
});

function evStyle(p: Placed) {
    const { gs } = week.value;
    const top = (p.startMin - gs * 60) / 60;
    const h = Math.max((p.endMin - p.startMin) / 60, 0.45);
    const bg = p.ev ? colorForType(p.ev.type, props.colors) : null;
    const style: Record<string, string> = {
        top: `calc(var(--hh) * ${top})`,
        height: `calc(var(--hh) * ${h} - 2px)`,
        left: `calc(100% * ${p.col} / ${p.cols} + 3px)`,
        width: `calc(100% / ${p.cols} - 6px)`,
        "--i": String(p.i),
    };
    if (bg) {
        style["--bg"] = bg;
        style["--fg"] = readableOn(bg);
    }
    return style;
}
function colorVars(type: string | null): Record<string, string> {
    const bg = colorForType(type, props.colors);
    return bg ? { "--bg": bg, "--fg": readableOn(bg) } : {};
}
// ---- Liste ouverte depuis un bloc « +N cours » ----
const openMore = ref<{ day: Ymd; key: string } | null>(null);
let moreTrigger: HTMLElement | null = null;
function toggleMore(day: Ymd, p: Placed, e: Event) {
    if (openMore.value?.key === p.key) return closeMore();
    moreTrigger = e.currentTarget as HTMLElement;
    openMore.value = { day, key: p.key };
    nextTick(() => document.getElementById("more-pop")?.focus());
}
function closeMore() {
    openMore.value = null;
    nextTick(() => moreTrigger?.focus());
}
function morePanel(c: { day: Ymd; placed: Placed[] }) {
    if (openMore.value?.day !== c.day) return null;
    return c.placed.find((p) => p.key === openMore.value!.key) ?? null;
}
watch(weekDays, () => (openMore.value = null));

function evLabel(ev: IcsEvent): string {
    return `${ev.type ? `${ev.type} · ` : ""}${hhmm(ev.startMin)}–${hhmm(ev.endMin)}`;
}
function evTitle(ev: IcsEvent): string {
    return [evLabel(ev), ev.summary, ev.location].filter(Boolean).join("\n");
}

const legend = computed(() => {
    const seen = new Set<string>();
    for (const e of events.value) if (e.type) seen.add(e.type);
    const list = [...seen].slice(0, 8);
    return list.map((type) => ({ type, style: colorVars(type) }));
});

const label = computed(() => {
    const days = weekDays.value;
    return weekLabel(days[0]!, days[days.length - 1]!);
});

const emptyWeek = computed(() => status.value === "ready" && week.value.count === 0);
const noEventsAtAll = computed(() => status.value === "ready" && events.value.length === 0);
const jumpTarget = computed<Ymd | null>(() => {
    if (!emptyWeek.value || noEventsAtAll.value) return null;
    const end = addDays(weekStart.value, 7);
    const next = events.value.find((e) => e.day >= end);
    if (next) return mondayOf(next.day);
    const prev = [...events.value].reverse().find((e) => e.lastDay < weekStart.value);
    return prev ? mondayOf(prev.day) : null;
});
const jumpLabel = computed(() =>
    jumpTarget.value && jumpTarget.value > weekStart.value
        ? "Aller à la prochaine semaine de cours"
        : "Revenir à la dernière semaine de cours",
);

// ---- Navigation ----
function go(w: Ymd, keepDay = false) {
    animate.value = false;
    weekStart.value = clampWeek(w);
    if (!keepDay) dayIdx.value = Math.max(0, todayIndex.value);
    dayIdx.value = Math.min(dayIdx.value, weekDays.value.length - 1);
    nextTick(() => goDay(dayIdx.value, true));
}
const prev = () => go(addDays(weekStart.value, -7), true);
const next = () => go(addDays(weekStart.value, 7), true);
const goToday = () => go(mondayOf(today.value));

// ---- Vue jour (mobile) : défilement horizontal avec accroche ----
const scroller = ref<HTMLElement>();
const chips = ref<HTMLElement>();
const reduce = () => window.matchMedia("(prefers-reduced-motion: reduce)").matches;

function dayWidth(): number {
    const s = scroller.value;
    const g = s?.querySelector<HTMLElement>(".gutter");
    return s ? s.clientWidth - (g ? g.offsetWidth : 0) : 0;
}
function chipsVisible(): boolean {
    return !!chips.value && chips.value.offsetParent !== null;
}
function goDay(i: number, instant = false) {
    if (!chipsVisible() || !scroller.value) return;
    scroller.value.scrollTo({
        left: i * dayWidth(),
        behavior: instant || reduce() ? "auto" : "smooth",
    });
}
function pickDay(i: number) {
    dayIdx.value = i;
    goDay(i);
}
let scrollTimer: ReturnType<typeof setTimeout> | undefined;
function onScroll() {
    if (!chipsVisible()) return;
    clearTimeout(scrollTimer);
    scrollTimer = setTimeout(() => {
        const w = dayWidth();
        if (!w || !scroller.value) return;
        const n = Math.max(
            0,
            Math.min(weekDays.value.length - 1, Math.round(scroller.value.scrollLeft / w)),
        );
        if (n !== dayIdx.value) dayIdx.value = n;
    }, 80);
}
function onResize() {
    if (props.open) goDay(dayIdx.value, true);
}
onMounted(() => window.addEventListener("resize", onResize));
onBeforeUnmount(() => {
    window.removeEventListener("resize", onResize);
    clearTimeout(animTimer);
    clearTimeout(scrollTimer);
});
// L'aperçu vient de s'ouvrir : replace la vue jour sur le bon jour.
watch(
    () => props.open,
    (o) => {
        if (o) nextTick(() => goDay(dayIdx.value, true));
    },
);

/** Silhouettes du chargement : (jour, début en heures, durée). */
const GHOST: [number, number, number][] = [
    [0, 9.5, 2],
    [0, 14, 2],
    [1, 8, 2],
    [1, 10.25, 2],
    [2, 8, 2],
    [2, 10.25, 2],
    [3, 9.5, 2],
    [3, 13.75, 3],
    [4, 9, 2],
    [4, 14, 2],
];
const ghosting = computed(() => status.value === "loading" || status.value === "error" || status.value === "idle");
const rowsShown = computed(() => (ghosting.value ? 11 : week.value.rows));
const gsShown = computed(() => (ghosting.value ? 8 : week.value.gs));
const adH = computed(() => (ghosting.value ? 0 : week.value.adRows * 26 + (week.value.adRows ? 4 : 0)));
const hourLabels = computed(() =>
    Array.from({ length: rowsShown.value - 1 }, (_, k) => ({
        k: k + 1,
        label: hhmm((gsShown.value + k + 1) * 60),
    })),
);
</script>

<template>
    <section
        id="pv"
        class="pv"
        aria-labelledby="pv-h"
        :aria-busy="status === 'loading' ? 'true' : 'false'"
        :style="{ '--rows': rowsShown, '--adh': `${adH}px` }"
    >
        <h2 id="pv-h" class="sr">Aperçu de ta semaine</h2>
        <div class="pv-top">
            <div class="nav">
                <button
                    type="button"
                    class="nb"
                    aria-label="Semaine précédente"
                    :disabled="status !== 'ready' || weekStart <= firstMonday"
                    @click="prev"
                >
                    <UiIcon name="chevron-left" :size="20" />
                </button>
                <button
                    type="button"
                    class="nb"
                    aria-label="Semaine suivante"
                    :disabled="status !== 'ready' || weekStart >= lastMonday"
                    @click="next"
                >
                    <UiIcon name="chevron-right" :size="20" />
                </button>
            </div>
            <button
                type="button"
                class="today-btn"
                :disabled="status !== 'ready' || weekStart === mondayOf(today)"
                @click="goToday"
            >
                Aujourd'hui
            </button>
            <p class="wlabel" aria-live="polite">{{ label }}</p>
            <button type="button" class="textbtn pv-hide" @click="emit('hide')">
                Masquer l'aperçu
            </button>
            <div class="pv-sub">
                <span>
                    Aperçu — les données viennent de Celcat<template v-if="feed?.stale">
                        (copie de secours, d'environ {{ feed.ageMinutes }} min)</template
                    >
                </span>
                <ul v-if="legend.length" class="legend" aria-label="Types de cours">
                    <li v-for="l in legend" :key="l.type">
                        <i :style="l.style" />{{ l.type }}
                    </li>
                </ul>
            </div>
        </div>

        <div
            ref="chips"
            class="dchips"
            role="group"
            aria-label="Aller à un jour"
        >
            <button
                v-for="(d, i) in weekDays"
                :key="d"
                type="button"
                class="dchip"
                :aria-current="i === dayIdx ? 'true' : 'false'"
                :aria-label="dayLong(d)"
                @click="pickDay(i)"
            >
                {{ weekdayShort(d) }} {{ dayNumber(d) }}
            </button>
        </div>

        <div class="stage" :class="{ anim: animate }">
            <div
                ref="scroller"
                class="scroller scroll-themed"
                tabindex="0"
                role="region"
                aria-label="Semaine, défile pour changer de jour"
                @scroll.passive="onScroll"
            >
                <div class="gutter" aria-hidden="true">
                    <div class="gh" />
                    <div v-if="adH" class="gad" />
                    <div class="gb">
                        <span
                            v-for="h in hourLabels"
                            :key="h.k"
                            class="h"
                            :style="{ top: `calc(var(--hh) * ${h.k})` }"
                            >{{ h.label }}</span
                        >
                    </div>
                </div>

                <template v-if="ghosting">
                    <div v-for="d in 5" :key="d" class="day">
                        <div class="dh" aria-hidden="true" />
                        <ol class="db" aria-hidden="true">
                            <template v-for="(g, k) in GHOST" :key="k">
                                <li
                                    v-if="g[0] === d - 1"
                                    class="ev ghost"
                                    :style="{
                                        top: `calc(var(--hh) * ${g[1] - 8})`,
                                        height: `calc(var(--hh) * ${g[2]} - 2px)`,
                                        left: '3px',
                                        width: 'calc(100% - 6px)',
                                    }"
                                />
                            </template>
                        </ol>
                    </div>
                </template>
                <template v-else>
                    <div
                        v-for="c in week.cols"
                        :key="c.day"
                        class="day"
                        :class="{ today: c.day === today }"
                    >
                        <div
                            class="dh"
                            aria-hidden="true"
                            :aria-current="c.day === today ? 'date' : undefined"
                        >
                            {{ weekdayShort(c.day) }} <b>{{ dayNumber(c.day) }}</b>
                        </div>
                        <div v-if="week.adRows" class="da">
                            <div
                                v-for="(a, k) in c.allDay"
                                :key="a.uid + k"
                                class="ad neutral-ev"
                                :style="{ ...colorVars(a.type), '--i': String(k) }"
                                :title="a.summary"
                            >
                                {{ a.summary }}
                            </div>
                        </div>
                        <ol class="db" :aria-label="dayLong(c.day)">
                            <template v-for="p in c.placed" :key="p.key">
                                <li
                                    v-if="p.ev"
                                    class="ev"
                                    :class="{ 'neutral-ev': !colorForType(p.ev.type, colors), tight: p.cols >= 3 }"
                                    :style="evStyle(p)"
                                    :title="evTitle(p.ev)"
                                >
                                    <span class="t mono">{{ evLabel(p.ev) }}</span>
                                    <strong>{{ p.ev.summary }}</strong>
                                    <span v-if="p.ev.location" class="r">{{ p.ev.location }}</span>
                                </li>
                                <li v-else class="ev ev-more" :style="evStyle(p)">
                                    <button
                                        type="button"
                                        class="more-b"
                                        aria-haspopup="dialog"
                                        :aria-expanded="openMore?.key === p.key ? 'true' : 'false'"
                                        @click="toggleMore(c.day, p, $event)"
                                    >
                                        <b>+{{ p.more.length }}</b>
                                        <span>cours</span>
                                    </button>
                                </li>
                            </template>
                            <li
                                v-if="morePanel(c)"
                                id="more-pop"
                                class="more-pop"
                                :class="{ end: week.cols.indexOf(c) >= 3 }"
                                role="dialog"
                                tabindex="-1"
                                :aria-label="`Autres cours du ${dayLong(c.day)}`"
                                :style="{ top: `calc(var(--hh) * ${(morePanel(c)!.startMin - week.gs * 60) / 60})` }"
                                @keydown.esc.stop="closeMore"
                            >
                                <div class="more-h">
                                    <span class="lbl-s">{{ morePanel(c)!.more.length }} autres cours en même temps</span>
                                    <button type="button" class="more-x" aria-label="Fermer la liste" @click="closeMore">
                                        <UiIcon name="close" :size="18" />
                                    </button>
                                </div>
                                <ul>
                                    <li
                                        v-for="m in morePanel(c)!.more"
                                        :key="m.uid + m.startMs"
                                        :style="colorVars(m.type)"
                                        :class="{ 'neutral-ev': !colorForType(m.type, colors) }"
                                    >
                                        <span class="t mono">{{ evLabel(m) }}</span>
                                        <strong>{{ m.summary }}</strong>
                                        <span v-if="m.location" class="r">{{ m.location }}</span>
                                    </li>
                                </ul>
                            </li>
                        </ol>
                    </div>
                </template>
            </div>

            <div v-if="status === 'error'" class="veil" role="alert">
                <div>
                    <p>
                        Impossible de charger ta semaine
                        <small>{{ errorMsg }}</small>
                    </p>
                    <button type="button" class="btn btn-s retry" @click="load(true, true)">
                        <UiIcon name="refresh" :size="18" />
                        Réessayer
                    </button>
                </div>
            </div>
            <div v-else-if="status === 'idle'" class="veil">
                <div>
                    <p>
                        Ta semaine apparaîtra ici
                        <small>Corrige d'abord le champ en erreur.</small>
                    </p>
                </div>
            </div>
            <div v-else-if="noEventsAtAll" class="veil" role="status">
                <div>
                    <p>
                        Aucun cours sur cette période
                        <small>Vérifie l'identifiant : Celcat ne signale pas les ressources inconnues.</small>
                    </p>
                </div>
            </div>
            <div v-else-if="emptyWeek" class="veil" role="status">
                <div>
                    <p>
                        Pas de cours cette semaine
                        <small>Vacances, ou rien de prévu pour l'instant.</small>
                    </p>
                    <button
                        v-if="jumpTarget"
                        type="button"
                        class="textbtn"
                        @click="go(jumpTarget)"
                    >
                        {{ jumpLabel }}
                    </button>
                </div>
            </div>
        </div>
    </section>
</template>
