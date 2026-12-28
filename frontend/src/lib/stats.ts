/** Données de la page de statistiques (`/admin/stats.json`, voir backend/src/stats.rs). */
import { addDays, type Ymd } from "./dates.ts";

export type App = "google" | "apple" | "outlook" | "other";

export interface Day {
  date: Ymd;
  reads: number;
  previews: number;
  searches: number;
  new_links: number;
  active_links: number;
  active_timetables: number;
  legacy_links: number;
  errors: number;
  stale: number;
  cache_hits: number;
  celcat_ok: number;
  celcat_errors: number;
  celcat_ms: number;
  latency: number[];
}

export interface Report {
  today: Ymd;
  active_days: number;
  /** Bornes hautes (ms) des tranches de `latency` ; la dernière tranche est ouverte. */
  latency_bounds: number[];
  days: Day[];
  timetables: {
    instance: string;
    kind: "group" | "room" | "module";
    resource: string;
    links: number;
    legacy: number;
    apps: App[];
    since: Ymd;
  }[];
  instances: { instance: string; timetables: number; links: number }[];
  apps: { app: App; links: number }[];
}

const emptyDay = (date: Ymd): Day => ({
  date,
  reads: 0,
  previews: 0,
  searches: 0,
  new_links: 0,
  active_links: 0,
  active_timetables: 0,
  legacy_links: 0,
  errors: 0,
  stale: 0,
  cache_hits: 0,
  celcat_ok: 0,
  celcat_errors: 0,
  celcat_ms: 0,
  latency: [],
});

/**
 * Les `count` derniers jours, sans trou, à partir du premier jour connu. Un jour sans aucune
 * requête garde le nombre de liens actifs de la veille.
 */
export function lastDays({ days, today }: Report, count: number): Day[] {
  const known = new Map(days.map((d) => [d.date, d]));
  const first = days[0]?.date ?? today;
  const from = addDays(today, 1 - count);
  const out: Day[] = [];
  let previous = emptyDay(first);
  for (let date = first; date <= today; date = addDays(date, 1)) {
    const { active_links, active_timetables, legacy_links } = previous;
    previous = known.get(date) ?? {
      ...emptyDay(date),
      active_links,
      active_timetables,
      legacy_links,
    };
    if (date >= from) out.push(previous);
  }
  return out;
}

type Counter = Exclude<keyof Day, "date" | "latency">;

export const sum = (days: Day[], key: Counter) => days.reduce((n, d) => n + d[key], 0);

/** Part en %, ou `null` s'il n'y a rien à compter. */
export const percent = (part: number, whole: number) =>
  whole > 0 ? (100 * part) / whole : null;

/** Borne (ms) sous laquelle tombent 95 % des réponses de Celcat ; `Infinity` pour la dernière tranche. */
export function latency95(days: Day[], bounds: number[]): number | null {
  const counts = Array.from({ length: bounds.length + 1 }, (_, i) =>
    days.reduce((n, d) => n + (d.latency[i] ?? 0), 0),
  );
  const total = counts.reduce((a, b) => a + b, 0);
  if (!total) return null;
  let seen = 0;
  const slot = counts.findIndex((n) => (seen += n) >= total * 0.95);
  return bounds[slot] ?? Infinity;
}

/** Graduations rondes de 0 jusqu'au premier palier ≥ max. */
export function ticks(max: number): number[] {
  const target = Math.max(max, 1) / 4;
  const power = 10 ** Math.floor(Math.log10(target));
  const step = Math.max(1, [1, 2, 5, 10].find((m) => m * power >= target)! * power);
  const out = [0];
  while (out[out.length - 1]! < max || out.length < 2) out.push(out[out.length - 1]! + step);
  return out;
}
