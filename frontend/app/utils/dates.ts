/**
 * Utilitaires de dates « calendaires » (AAAA-MM-JJ), indépendants du fuseau
 * du navigateur : toute l'interface raisonne en heure de Paris.
 */
export const PARIS_TZ = "Europe/Paris";

export type Ymd = string;

const MS_DAY = 86_400_000;

const toUtc = (ymd: Ymd): number => {
  const [y, m, d] = ymd.split("-").map(Number);
  return Date.UTC(y!, m! - 1, d!);
};
const fromUtc = (ms: number): Ymd => new Date(ms).toISOString().slice(0, 10);

export function addDays(ymd: Ymd, n: number): Ymd {
  return fromUtc(toUtc(ymd) + n * MS_DAY);
}

/** Jour de la semaine, lundi = 0 … dimanche = 6. */
export function weekday(ymd: Ymd): number {
  return (new Date(toUtc(ymd)).getUTCDay() + 6) % 7;
}

export function mondayOf(ymd: Ymd): Ymd {
  return addDays(ymd, -weekday(ymd));
}

export function diffDays(a: Ymd, b: Ymd): number {
  return Math.round((toUtc(b) - toUtc(a)) / MS_DAY);
}

let parisParts: Intl.DateTimeFormat | null = null;
function parisFormatter(): Intl.DateTimeFormat {
  return (parisParts ??= new Intl.DateTimeFormat("en-CA", {
    timeZone: PARIS_TZ,
    hourCycle: "h23",
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  }));
}

/** Heure murale à Paris d'un instant. */
export function parisWall(ms: number): { day: Ymd; minutes: number } {
  const p: Record<string, string> = {};
  for (const part of parisFormatter().formatToParts(new Date(ms))) p[part.type] = part.value;
  return {
    day: `${p.year}-${p.month}-${p.day}`,
    minutes: Number(p.hour) * 60 + Number(p.minute),
  };
}

/** Instant (ms UTC) correspondant à une heure murale à Paris. */
export function parisToMs(day: Ymd, minutes: number): number {
  const guess = toUtc(day) + minutes * 60_000;
  // Décalage de Paris autour de l'instant estimé (deux passes : changements d'heure).
  const offset = (t: number) => {
    const w = parisWall(t);
    return toUtc(w.day) + w.minutes * 60_000 - t;
  };
  return guess - offset(guess - offset(guess));
}

export function todayParis(): Ymd {
  return parisWall(Date.now()).day;
}

const fmt = (opts: Intl.DateTimeFormatOptions) =>
  new Intl.DateTimeFormat("fr-FR", { timeZone: "UTC", ...opts });
const fDay = fmt({ day: "numeric", month: "long" });
const fDayYear = fmt({ day: "numeric", month: "long", year: "numeric" });
const fShort = fmt({ weekday: "short" });
const fLong = fmt({ weekday: "long", day: "numeric", month: "long" });

const asDate = (ymd: Ymd) => new Date(toUtc(ymd));

export const dayNumber = (ymd: Ymd) => Number(ymd.slice(8));
export const weekdayShort = (ymd: Ymd) => fShort.format(asDate(ymd)).replace(".", "");
export const dayLong = (ymd: Ymd) => fLong.format(asDate(ymd));
export const dayMonth = (ymd: Ymd) => fDay.format(asDate(ymd));

export function weekLabel(monday: Ymd, lastDay: Ymd): string {
  const same = monday.slice(0, 7) === lastDay.slice(0, 7);
  return same
    ? `${dayNumber(monday)} – ${fDayYear.format(asDate(lastDay))}`
    : `${fDay.format(asDate(monday))} – ${fDayYear.format(asDate(lastDay))}`;
}

export function hhmm(minutes: number): string {
  const m = Math.round(minutes);
  return `${String(Math.floor(m / 60)).padStart(2, "0")}:${String(m % 60).padStart(2, "0")}`;
}

/** « lundi 14 décembre à 09:30 », en heure de Paris. */
export function formatNext(ms: number): string {
  const w = parisWall(ms);
  return `${dayLong(w.day)} à ${hhmm(w.minutes)}`;
}
