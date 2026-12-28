import { batch, useSignal } from "@preact/signals";
import type { JSX } from "preact";
import { useEffect, useLayoutEffect, useMemo, useRef } from "preact/hooks";
import { colorForType, readableOn, type ColorRow } from "../lib/courseColors.ts";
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
} from "../lib/dates.ts";
import { hasFreshIcsFeed, loadIcsFeed, type IcsFeed } from "../lib/feed.ts";
import type { IcsEvent } from "../lib/ics.ts";
import { buildWeek, weekDays, type Placed } from "../lib/week.ts";
import Icon from "./Icon.tsx";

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

const hours = (h: number) => `calc(var(--hh) * ${h})`;
const reducedMotion = () => matchMedia("(prefers-reduced-motion: reduce)").matches;

function colorVars(type: string | null, colors: ColorRow[]): Record<string, string> {
  const bg = colorForType(type, colors);
  return bg ? { "--bg": bg, "--fg": readableOn(bg) } : {};
}
const neutral = (type: string | null, colors: ColorRow[]) =>
  colorForType(type, colors) ? "" : " neutral-ev";

const evLabel = (ev: IcsEvent) =>
  `${ev.type ? `${ev.type} · ` : ""}${hhmm(ev.startMin)}–${hhmm(ev.endMin)}`;

function EventText({ ev }: { ev: IcsEvent }) {
  return (
    <>
      <span class="t mono">{evLabel(ev)}</span> <strong>{ev.summary}</strong>{" "}
      {ev.location && <span class="r">{ev.location}</span>}
    </>
  );
}

function boxStyle(p: Placed, firstHour: number): Record<string, string> {
  const h = Math.max((p.endMin - p.startMin) / 60, 0.45);
  return {
    top: hours(p.startMin / 60 - firstHour),
    height: `calc(var(--hh) * ${h} - 2px)`,
    left: `calc(100% * ${p.col} / ${p.cols} + 3px)`,
    width: `calc(100% / ${p.cols} - 6px)`,
    "--i": String(p.i),
  };
}

interface Props {
  /** Lien ICS à lire (même requête que « Vérifier »). */
  url: string;
  /** Bornes de la période demandée : limitent la navigation. */
  from: Ymd;
  to: Ymd;
  colors: ColorRow[];
  /** L'aperçu est visible : on ne lit l'ICS que dans ce cas. */
  open: boolean;
  onHide: () => void;
}

export default function WeekPreview({ url, from, to, colors, open, onHide }: Props) {
  const status = useSignal<"idle" | "loading" | "ready" | "error">("idle");
  const feed = useSignal<IcsFeed | null>(null);
  const errorMsg = useSignal("");
  const weekStart = useSignal<Ymd>(mondayOf(todayParis()));
  const dayIdx = useSignal(0);
  /** Animation d'apparition des cours : une seule fois, à l'arrivée des données. */
  const animate = useSignal(false);
  /** Bloc « +N cours » ouvert. */
  const openMore = useSignal<string | null>(null);

  const scroller = useRef<HTMLDivElement>(null);
  const chips = useRef<HTMLDivElement>(null);
  const moreTrigger = useRef<HTMLElement | null>(null);
  const loadedUrl = useRef("");
  const turn = useRef(0);
  const scrollTimer = useRef<ReturnType<typeof setTimeout>>(undefined);

  const events = feed.value?.events ?? [];
  const today = todayParis();
  const ready = status.value === "ready";

  // ---- Bornes de navigation ----
  const range = useMemo(() => {
    let [first, last] = [from, to];
    for (const e of events) {
      if (e.day < first) first = e.day;
      if (e.lastDay > last) last = e.lastDay;
    }
    return { first: mondayOf(first), last: mondayOf(last) };
  }, [events, from, to]);
  const clampWeek = (w: Ymd, { first, last } = range) => (w < first ? first : w > last ? last : w);

  function initialWeek(list: IcsEvent[]): Ymd {
    const monday = mondayOf(today);
    // Le week-end, on montre la semaine suivante, sauf s'il y a cours ce week-end.
    const weekendCourses = list.some(
      (e) => e.lastDay >= addDays(monday, 5) && e.day <= addDays(monday, 6),
    );
    return weekday(today) >= 5 && !weekendCourses ? addDays(monday, 7) : monday;
  }

  async function load(force = false) {
    const mine = ++turn.current;
    const cached = !force && hasFreshIcsFeed(url);
    if (!cached) status.value = "loading";
    try {
      const f = await loadIcsFeed(url, force);
      if (mine !== turn.current) return;
      loadedUrl.current = url;
      batch(() => {
        feed.value = f;
        const monday = clampWeek(initialWeek(f.events));
        weekStart.value = monday;
        dayIdx.value = Math.max(0, weekDays(f.events, monday).indexOf(today));
        status.value = "ready";
        animate.value = !cached;
      });
    } catch (e) {
      if (mine !== turn.current) return;
      errorMsg.value = (e as Error).message;
      status.value = "error";
    }
  }

  useEffect(() => {
    if (!url) {
      turn.current++;
      status.value = "idle";
    } else if (open && (url !== loadedUrl.current || status.value !== "ready")) void load();
  }, [url, open]);

  useEffect(() => {
    if (!animate.value) return;
    const timer = setTimeout(() => (animate.value = false), 1600);
    return () => clearTimeout(timer);
  }, [animate.value]);

  // ---- Semaine affichée ----
  const days = useMemo(() => weekDays(events, weekStart.value), [events, weekStart.value]);
  const week = useMemo(() => buildWeek(events, days), [events, days]);
  const legend = useMemo(
    () => [...new Set(events.map((e) => e.type).filter((t) => t !== null))].slice(0, 8),
    [events],
  );
  const noEventsAtAll = ready && events.length === 0;
  const emptyWeek = ready && week.empty;
  let jumpTarget: Ymd | null = null;
  if (emptyWeek && !noEventsAtAll) {
    const next = events.find((e) => e.day >= addDays(weekStart.value, 7));
    const target = next ?? events.findLast((e) => e.lastDay < weekStart.value);
    jumpTarget = target ? mondayOf(target.day) : null;
  }

  // ---- Navigation ----
  function go(w: Ymd, keepDay = false) {
    batch(() => {
      animate.value = false;
      weekStart.value = clampWeek(w);
      const next = weekDays(events, weekStart.value);
      const day = keepDay ? dayIdx.value : Math.max(0, next.indexOf(today));
      dayIdx.value = Math.min(day, next.length - 1);
      openMore.value = null;
    });
  }

  // ---- Vue jour (mobile) : défilement horizontal avec accroche ----
  const chipsVisible = () => !!chips.current && chips.current.offsetParent !== null;
  function dayWidth(): number {
    const s = scroller.current;
    const gutter = s?.querySelector<HTMLElement>(".gutter")?.offsetWidth ?? 0;
    return s ? s.clientWidth - gutter : 0;
  }
  function goDay(i: number, instant = false) {
    if (!chipsVisible()) return;
    const behavior = instant || reducedMotion() ? "auto" : "smooth";
    scroller.current?.scrollTo({ left: i * dayWidth(), behavior });
  }
  function onScroll() {
    if (!chipsVisible()) return;
    clearTimeout(scrollTimer.current);
    scrollTimer.current = setTimeout(() => {
      const w = dayWidth();
      if (!w || !scroller.current) return;
      const n = Math.round(scroller.current.scrollLeft / w);
      dayIdx.value = Math.max(0, Math.min(days.length - 1, n));
    }, 80);
  }
  // Nouvelle semaine, nouvelles données ou ouverture : replace la vue sur le bon jour.
  useLayoutEffect(() => {
    if (!open) return;
    const place = () => goDay(dayIdx.value, true);
    place();
    window.addEventListener("resize", place);
    return () => window.removeEventListener("resize", place);
  }, [open, days, status.value]);
  useEffect(() => () => clearTimeout(scrollTimer.current), []);

  // ---- Liste ouverte depuis un bloc « +N cours » ----
  useLayoutEffect(() => {
    if (openMore.value) document.getElementById("more-pop")?.focus();
  }, [openMore.value]);
  function closeMore() {
    openMore.value = null;
    moreTrigger.current?.focus();
  }

  const ghosting = !ready;
  const rows = ghosting ? 11 : week.rows;
  const firstHour = ghosting ? 8 : week.firstHour;
  const adH = ghosting || !week.allDayRows ? 0 : week.allDayRows * 26 + 4;

  function dayColumn(c: (typeof week.cols)[number], index: number) {
    const panel = c.placed.find((p) => p.key === openMore.value);
    return (
      <div key={c.day} class={`day${c.day === today ? " today" : ""}`}>
        <div
          class="dh"
          aria-hidden="true"
          aria-current={c.day === today ? "date" : undefined}
        >
          {weekdayShort(c.day)} <b>{dayNumber(c.day)}</b>
        </div>
        {week.allDayRows > 0 && (
          <div class="da">
            {c.allDay.map((a, k) => (
              <div
                key={a.uid + k}
                class="ad neutral-ev"
                style={{ ...colorVars(a.type, colors), "--i": String(k) }}
                title={a.summary}
              >
                {a.summary}
              </div>
            ))}
          </div>
        )}
        <ol class="db" aria-label={dayLong(c.day)}>
          {c.placed.map((p) =>
            p.ev ? (
              <li
                key={p.key}
                class={`ev${neutral(p.ev.type, colors)}`}
                style={{ ...boxStyle(p, firstHour), ...colorVars(p.ev.type, colors) }}
                title={[evLabel(p.ev), p.ev.summary, p.ev.location].filter(Boolean).join("\n")}
              >
                <EventText ev={p.ev} />
              </li>
            ) : (
              <li key={p.key} class="ev ev-more" style={boxStyle(p, firstHour)}>
                <button
                  type="button"
                  class="more-b"
                  aria-haspopup="dialog"
                  aria-expanded={p === panel ? "true" : "false"}
                  onClick={(e) => {
                    if (p === panel) return closeMore();
                    moreTrigger.current = e.currentTarget;
                    openMore.value = p.key;
                  }}
                >
                  <b>+{p.more.length}</b> <span>cours</span>
                </button>
              </li>
            ),
          )}
          {panel && (
            <li>
<div
              id="more-pop"
              class={`more-pop${index >= 3 ? " end" : ""}`}
              role="dialog"
              tabIndex={-1}
              aria-label={`Autres cours du ${dayLong(c.day)}`}
              style={{ top: hours(panel.startMin / 60 - firstHour) }}
              onKeyDown={(e) => {
                if (e.key !== "Escape") return;
                e.stopPropagation();
                closeMore();
              }}
            >
              <div class="more-h">
                <span class="lbl-s">{panel.more.length} autres cours en même temps</span>
                <button
                  type="button"
                  class="more-x"
                  aria-label="Fermer la liste"
                  onClick={closeMore}
                >
                  <Icon name="close" size={18} />
                </button>
              </div>
              <ul>
                {panel.more.map((m) => (
                  <li
                    key={m.uid + m.startMs}
                    class={neutral(m.type, colors).trim()}
                    style={colorVars(m.type, colors)}
                  >
                    <EventText ev={m} />
                  </li>
                ))}
              </ul>
            </div>
</li>
          )}
        </ol>
      </div>
    );
  }

  const ghostColumn = (d: number) => (
    <div key={d} class="day">
      <div class="dh" aria-hidden="true" />
      <ol class="db" aria-hidden="true">
        {GHOST.filter((g) => g[0] === d).map(([, at, length]) => (
          <li
            key={at}
            class="ev ghost"
            style={{
              top: hours(at - 8),
              height: `calc(var(--hh) * ${length} - 2px)`,
              left: "3px",
              width: "calc(100% - 6px)",
            }}
          />
        ))}
      </ol>
    </div>
  );

  const veil = (title: string, detail: string, action?: JSX.Element | false, alert = false) => (
    <div class="veil" role={alert ? "alert" : "status"}>
      <div>
        <p>
          {title} <small>{detail}</small>
        </p>
        {action}
      </div>
    </div>
  );

  const nav = (label: string, icon: "chevron-left" | "chevron-right", step: number, off: boolean) => (
    <button
      type="button"
      class="nb"
      aria-label={label}
      disabled={!ready || off}
      onClick={() => go(addDays(weekStart.value, step), true)}
    >
      <Icon name={icon} size={20} />
    </button>
  );

  return (
    <section
      id="pv"
      class="pv"
      aria-labelledby="pv-h"
      aria-busy={status.value === "loading" ? "true" : "false"}
      style={{ "--rows": String(rows), "--adh": `${adH}px` }}
    >
      <h2 id="pv-h" class="sr">
        Aperçu de ta semaine
      </h2>
      <div class="pv-top">
        <div class="nav">
          {nav("Semaine précédente", "chevron-left", -7, weekStart.value <= range.first)}
          {nav("Semaine suivante", "chevron-right", 7, weekStart.value >= range.last)}
        </div>
        <button
          type="button"
          class="today-btn"
          disabled={!ready || weekStart.value === mondayOf(today)}
          onClick={() => go(mondayOf(today))}
        >
          Aujourd'hui
        </button>
        <p class="wlabel" aria-live="polite">
          {weekLabel(days[0]!, days[days.length - 1]!)}
        </p>
        <button type="button" class="textbtn pv-hide" onClick={onHide}>
          Masquer l'aperçu
        </button>
        <div class="pv-sub">
          <span>
            Aperçu — les données viennent de Celcat
            {feed.value?.stale && ` (copie de secours, d'environ ${feed.value.ageMinutes} min)`}
          </span>
          {legend.length > 0 && (
            <ul class="legend" aria-label="Types de cours">
              {legend.map((type) => (
                <li key={type}>
                  <i style={colorVars(type, colors)} />
                  {type}
                </li>
              ))}
            </ul>
          )}
        </div>
      </div>

      <div ref={chips} class="dchips" role="group" aria-label="Aller à un jour">
        {days.map((d, i) => (
          <button
            key={d}
            type="button"
            class="dchip"
            aria-current={i === dayIdx.value ? "true" : "false"}
            aria-label={dayLong(d)}
            onClick={() => {
              dayIdx.value = i;
              goDay(i);
            }}
          >
            {weekdayShort(d)} {dayNumber(d)}
          </button>
        ))}
      </div>

      <div class={`stage${animate.value ? " anim" : ""}`}>
        <div
          ref={scroller}
          class="scroller scroll-themed"
          tabIndex={0}
          role="region"
          aria-label="Semaine, défile pour changer de jour"
          onScroll={onScroll}
        >
          <div class="gutter" aria-hidden="true">
            <div class="gh" />
            {adH > 0 && <div class="gad" />}
            <div class="gb">
              {Array.from({ length: rows - 1 }, (_, k) => (
                <span key={k} class="h" style={{ top: hours(k + 1) }}>
                  {hhmm((firstHour + k + 1) * 60)}
                </span>
              ))}
            </div>
          </div>
          {ghosting ? [0, 1, 2, 3, 4].map(ghostColumn) : week.cols.map(dayColumn)}
        </div>

        {status.value === "error" &&
          veil(
            "Impossible de charger ta semaine",
            errorMsg.value,
            <button type="button" class="btn btn-s retry" onClick={() => load(true)}>
              <Icon name="refresh" size={18} />
              Réessayer
            </button>,
            true,
          )}
        {status.value === "idle" &&
          veil("Ta semaine apparaîtra ici", "Corrige d'abord le champ en erreur.")}
        {noEventsAtAll
          ? veil(
              "Aucun cours sur cette période",
              "Vérifie l'identifiant : Celcat ne signale pas les ressources inconnues.",
            )
          : emptyWeek &&
            veil(
              "Pas de cours cette semaine",
              "Vacances, ou rien de prévu pour l'instant.",
              jumpTarget !== null && (
                <button type="button" class="textbtn" onClick={() => go(jumpTarget)}>
                  {jumpTarget > weekStart.value
                    ? "Aller à la prochaine semaine de cours"
                    : "Revenir à la dernière semaine de cours"}
                </button>
              ),
            )}
      </div>
    </section>
  );
}
