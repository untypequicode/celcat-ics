import { addDays, parisToMs, parisWall, type Ymd } from "~/utils/dates";

/**
 * Lecture minimale d'un fichier ICS (celui produit par le backend) :
 * suffisant pour dessiner l'aperçu de la semaine et compter les cours.
 * Les heures sont converties en heure murale de Paris.
 */
export interface IcsEvent {
  uid: string;
  summary: string;
  location: string;
  description: string;
  /** Type de cours (CM, TD, TP, Examen…) ; null s'il n'est pas indiqué. */
  type: string | null;
  allDay: boolean;
  /** Premier jour (Paris), AAAA-MM-JJ. */
  day: Ymd;
  /** Dernier jour inclus (identique à `day` pour un cours horaire). */
  lastDay: Ymd;
  /** Minutes depuis minuit (Paris) ; 0 et 1440 pour une journée entière. */
  startMin: number;
  endMin: number;
  /** Instants en ms UTC (début des journées entières : minuit à Paris). */
  startMs: number;
  endMs: number;
}

/** Recolle les lignes pliées (RFC 5545 : une ligne qui commence par un espace ou une tabulation continue la précédente). */
export function unfold(text: string): string[] {
  return text.replace(/\r?\n[ \t]/g, "").split(/\r?\n/);
}

export function unescapeText(value: string): string {
  return value.replace(/\\([nN,;\\])/g, (_, c: string) => (c === "n" || c === "N" ? "\n" : c));
}

interface Prop {
  name: string;
  params: string;
  value: string;
}

function parseLine(line: string): Prop | null {
  const m = line.match(/^([A-Za-z0-9-]+)((?:;[^:]*)?):(.*)$/);
  if (!m) return null;
  return { name: m[1]!.toUpperCase(), params: m[2]!.toUpperCase(), value: m[3]! };
}

interface ParsedDate {
  allDay: boolean;
  day: Ymd;
  minutes: number;
  ms: number;
}

function parseDate(p: Prop): ParsedDate | null {
  const v = p.value.trim();
  const date = v.match(/^(\d{4})(\d{2})(\d{2})$/);
  if (date) {
    const day = `${date[1]}-${date[2]}-${date[3]}`;
    return { allDay: true, day, minutes: 0, ms: parisToMs(day, 0) };
  }
  const dt = v.match(/^(\d{4})(\d{2})(\d{2})T(\d{2})(\d{2})(\d{2})?(Z?)$/);
  if (!dt) return null;
  const [, y, mo, d, h, mi, , z] = dt;
  if (z) {
    const ms = Date.UTC(+y!, +mo! - 1, +d!, +h!, +mi!);
    const w = parisWall(ms);
    return { allDay: false, day: w.day, minutes: w.minutes, ms };
  }
  // Heure flottante ou avec TZID : on la lit comme une heure murale de Paris.
  const day = `${y}-${mo}-${d}`;
  const minutes = +h! * 60 + +mi!;
  return { allDay: false, day, minutes, ms: parisToMs(day, minutes) };
}

/** Extrait le type de cours : CATEGORIES s'il existe, sinon la ligne « Type: … » de la description. */
export function courseType(categories: string | null, description: string): string | null {
  const cat = categories?.split(",")[0]?.trim();
  if (cat) return cat;
  const m = description.match(/^Type:\s*(.+)$/m);
  return m ? m[1]!.trim() || null : null;
}

export function parseIcs(text: string): IcsEvent[] {
  const events: IcsEvent[] = [];
  let cur: Record<string, Prop> | null = null;

  for (const line of unfold(text)) {
    if (line === "BEGIN:VEVENT") {
      cur = {};
      continue;
    }
    if (line === "END:VEVENT") {
      if (cur) {
        const ev = toEvent(cur);
        if (ev) events.push(ev);
      }
      cur = null;
      continue;
    }
    if (!cur) continue;
    const prop = parseLine(line);
    if (prop && !(prop.name in cur)) cur[prop.name] = prop;
  }
  return events.sort((a, b) => a.startMs - b.startMs || a.endMs - b.endMs);
}

function toEvent(p: Record<string, Prop>): IcsEvent | null {
  const start = p.DTSTART ? parseDate(p.DTSTART) : null;
  if (!start) return null;
  const end = p.DTEND ? parseDate(p.DTEND) : null;
  const text = (k: string) => (p[k] ? unescapeText(p[k]!.value) : "");
  const description = text("DESCRIPTION");
  const type = courseType(p.CATEGORIES ? unescapeText(p.CATEGORIES.value) : null, description);
  const base = {
    uid: text("UID"),
    summary: text("SUMMARY"),
    location: text("LOCATION"),
    description,
    type,
  };

  if (start.allDay) {
    // DTEND est exclusif pour une journée entière.
    const lastDay = end && end.day > start.day ? addDays(end.day, -1) : start.day;
    return {
      ...base,
      allDay: true,
      day: start.day,
      lastDay,
      startMin: 0,
      endMin: 1440,
      startMs: start.ms,
      endMs: parisToMs(addDays(lastDay, 1), 0),
    };
  }

  const endMs = end && end.ms > start.ms ? end.ms : start.ms + 3_600_000;
  const endWall = end && end.ms > start.ms ? end : { day: start.day, minutes: start.minutes + 60 };
  const sameDay = endWall.day === start.day;
  return {
    ...base,
    allDay: false,
    day: start.day,
    lastDay: start.day,
    startMin: start.minutes,
    endMin: sameDay ? Math.max(endWall.minutes, start.minutes + 15) : 1440,
    startMs: start.ms,
    endMs,
  };
}
