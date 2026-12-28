import { addDays, type Ymd } from "./dates.ts";
import type { IcsEvent } from "./ics.ts";

/** Un cours, ou un regroupement « +N cours » quand `more` est rempli. */
export interface Placed {
  ev: IcsEvent | null;
  more: IcsEvent[];
  startMin: number;
  endMin: number;
  col: number;
  cols: number;
  /** Rang d'apparition (animation). */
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
  const { startMin, endMin } = ev;
  return { ev, more: [], startMin, endMin, col, cols, i: 0, key: ev.uid + ev.startMs };
}

/** Regroupe des cours triés par plages horaires continues. */
function groupHidden(hidden: IcsEvent[]): Placed[] {
  const groups: IcsEvent[][] = [];
  let end = -1;
  for (const ev of hidden) {
    if (!groups.length || ev.startMin >= end) {
      groups.push([]);
      end = ev.endMin;
    }
    groups[groups.length - 1]!.push(ev);
    end = Math.max(end, ev.endMin);
  }
  return groups.map((more) => {
    // Un seul cours caché : il tient dans la colonne, inutile de le regrouper.
    if (more.length === 1) return single(more[0]!, MAX_COLS - 1, MAX_COLS);
    const startMin = more[0]!.startMin;
    const endMin = Math.max(...more.map((e) => e.endMin));
    const key = `more-${more[0]!.uid}${startMin}`;
    return { ev: null, more, startMin, endMin, col: MAX_COLS - 1, cols: MAX_COLS, i: 0, key };
  });
}

/** Répartit en colonnes les cours qui se chevauchent. */
export function layoutDay(list: IcsEvent[]): Placed[] {
  const sorted = [...list].sort((a, b) => a.startMin - b.startMin || b.endMin - a.endMin);
  const out: Placed[] = [];
  let cluster: { ev: IcsEvent; col: number }[] = [];
  let colEnds: number[] = [];
  let clusterEnd = -1;
  const flush = () => {
    const cols = colEnds.length;
    if (cols <= MAX_COLS) out.push(...cluster.map((c) => single(c.ev, c.col, cols)));
    else {
      const shown = cluster.filter((c) => c.col === 0);
      const hidden = cluster.filter((c) => c.col > 0).map((c) => c.ev);
      out.push(...shown.map((c) => single(c.ev, 0, MAX_COLS)), ...groupHidden(hidden));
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

/** Lundi → vendredi ; samedi et dimanche seulement s'ils ont des cours. */
export function weekDays(events: IcsEvent[], monday: Ymd): Ymd[] {
  const has = (d: Ymd) => events.some((e) => e.day <= d && e.lastDay >= d);
  const n = has(addDays(monday, 6)) ? 7 : has(addDays(monday, 5)) ? 6 : 5;
  return Array.from({ length: n }, (_, i) => addDays(monday, i));
}

/** Contenu de la grille : colonnes par jour et plage horaire affichée. */
export function buildWeek(events: IcsEvent[], days: Ymd[]) {
  const timed = events.filter((e) => !e.allDay && days.includes(e.day));
  const firstHour = Math.min(8, ...timed.map((e) => Math.floor(e.startMin / 60)));
  const lastHour = Math.max(19, ...timed.map((e) => Math.ceil(e.endMin / 60)));
  let i = 0;
  const cols = days.map((day) => ({
    day,
    allDay: events.filter((e) => e.allDay && e.day <= day && e.lastDay >= day),
    placed: layoutDay(timed.filter((e) => e.day === day)).map((p) => ({ ...p, i: i++ })),
  }));
  return {
    cols,
    firstHour,
    rows: lastHour - firstHour,
    allDayRows: Math.max(...cols.map((c) => c.allDay.length)),
    empty: cols.every((c) => !c.allDay.length && !c.placed.length),
  };
}
