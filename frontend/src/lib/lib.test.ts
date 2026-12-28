// Tests des fonctions pures : `node --test` (TypeScript lu directement par Node).
import assert from "node:assert/strict";
import { test } from "node:test";
import { parseCelcatUrl } from "./celcatUrl.ts";
import { parisToMs, parisWall, weekLabel } from "./dates.ts";
import { parseIcs, type IcsEvent } from "./ics.ts";
import { normalizeBaseUrl } from "./instances.ts";
import { lastDays, latency95, ticks, type Day, type Report } from "./stats.ts";
import { buildWeek, layoutDay, weekDays } from "./week.ts";

const ics = (body: string) => `BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\n${body}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n`;

test("lit un cours, avec lignes pliées et textes échappés", () => {
  const [ev] = parseIcs(
    ics(
      "UID:1\r\nDTSTART:20261202T130000Z\r\nDTEND:20261202T160000Z\r\nSUMMARY:Algo\\, gra\r\n phes\r\nDESCRIPTION:Type: TD\\nEnseignant(s): X",
    ),
  );
  assert.equal(ev?.summary, "Algo, graphes");
  assert.deepEqual([ev?.type, ev?.day, ev?.startMin, ev?.endMin], ["TD", "2026-12-02", 840, 1020]);
});

test("journée entière : la fin est exclue", () => {
  const [ev] = parseIcs(ics("UID:1\r\nDTSTART;VALUE=DATE:20261026\r\nDTEND;VALUE=DATE:20261030"));
  assert.deepEqual([ev?.allDay, ev?.day, ev?.lastDay], [true, "2026-10-26", "2026-10-29"]);
});

test("changement d'heure à Paris", () => {
  for (const [day, minutes] of [["2026-03-29", 600], ["2026-10-25", 600]] as const)
    assert.deepEqual(parisWall(parisToMs(day, minutes)), { day, minutes });
  assert.equal(weekLabel("2026-12-28", "2027-01-01"), "28 décembre – 1 janvier 2027");
});

test("liens Celcat collés", () => {
  const { link } = parseCelcatUrl(
    "https://celcat.u-bordeaux.fr/calendar/cal?vt=agendaWeek&et=room&fid0=A22%2F%20Salle%20201",
  );
  assert.deepEqual(link, {
    baseUrl: "https://celcat.u-bordeaux.fr/calendar",
    resourceType: "room",
    resourceId: "A22/ Salle 201",
  });
  for (const bad of ["nope", "https://a.fr/", "javascript:alert(1)?fid0=x"])
    assert.ok(parseCelcatUrl(bad).error, bad);
  assert.equal(normalizeBaseUrl("https://a.fr/x/calendar/cal?fid0=1"), "https://a.fr/x/calendar");
  assert.equal(normalizeBaseUrl("javascript:alert(1)"), "");
});

const course = (startMin: number, endMin: number, uid = `${startMin}`) =>
  ({ uid, startMin, endMin, day: "2026-12-02", lastDay: "2026-12-02", allDay: false }) as IcsEvent;

test("cours en parallèle : deux colonnes, puis regroupement", () => {
  const two = layoutDay([course(480, 600, "a"), course(540, 660, "b"), course(700, 760, "c")]);
  assert.deepEqual(two.map((p) => [p.col, p.cols]), [[0, 2], [1, 2], [0, 1]]);
  const many = layoutDay(["a", "b", "c", "d"].map((u) => course(480, 600, u)));
  assert.equal(many.length, 2);
  assert.deepEqual([many[1]?.ev, many[1]?.more.length], [null, 3]);
});

test("grille de la semaine", () => {
  const events = [course(420, 1260)];
  const week = buildWeek(events, weekDays(events, "2026-11-30"));
  assert.deepEqual([week.cols.length, week.firstHour, week.rows, week.empty], [5, 7, 14, false]);
  const weekend = [{ ...course(480, 600), day: "2026-12-06", lastDay: "2026-12-06" }];
  assert.equal(weekDays(weekend, "2026-11-30").length, 7);
  assert.equal(buildWeek([], weekDays([], "2026-11-30")).empty, true);
});

test("statistiques", () => {
  const day = (date: string, part: Partial<Day>) => ({ date, latency: [], reads: 0, ...part }) as Day;
  const report = {
    today: "2026-12-05",
    days: [day("2026-12-01", { active_links: 4 }), day("2026-12-04", { active_links: 6 })],
  } as Partial<Report> as Report;
  assert.deepEqual(lastDays(report, 30).map((d) => d.active_links), [4, 4, 4, 6, 6]);
  assert.equal(lastDays(report, 2).length, 2);
  assert.equal(lastDays({ ...report, days: [] }, 30).length, 1);
  assert.equal(latency95([day("x", { latency: [90, 9, 1] })], [250, 500]), 500);
  assert.equal(latency95([day("x", { latency: [0, 0, 1] })], [250, 500]), Infinity);
  assert.equal(latency95([], [250]), null);
  assert.deepEqual([ticks(0), ticks(7), ticks(130)], [[0, 1], [0, 2, 4, 6, 8], [0, 50, 100, 150]]);
});
