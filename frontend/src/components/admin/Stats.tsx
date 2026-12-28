import { useSignal } from "@preact/signals";
import { useEffect } from "preact/hooks";
import { dayMonth } from "../../lib/dates.ts";
import { instanceLabel } from "../../lib/instances.ts";
import {
  lastDays,
  latency95,
  percent,
  sum,
  type App,
  type Day,
  type Report,
} from "../../lib/stats.ts";
import TimeChart from "./TimeChart.tsx";

const number = new Intl.NumberFormat("fr-FR");
const APPS: Record<App, string> = {
  google: "Google Agenda",
  apple: "Apple Calendrier",
  outlook: "Outlook",
  other: "Autres",
};
const KINDS = { group: "Groupe", room: "Salle", module: "Matière" };
const PERIODS = [
  { days: 30, label: "30 jours" },
  { days: 90, label: "90 jours" },
  { days: 396, label: "13 mois" },
];

const plural = (n: number, one: string, many = `${one}s`) =>
  `${number.format(n)} ${n > 1 ? many : one}`;
const pct = (v: number | null) =>
  v === null ? "—" : `${v.toLocaleString("fr-FR", { maximumFractionDigits: 1 })} %`;
const instanceName = (url: string) => instanceLabel(url).name;

function Tile({ label, value, detail }: { label: string; value: string; detail?: string }) {
  return (
    <div class="tile">
      <dt>{label}</dt>
      <dd>
        {value}
        {detail && <small>{detail}</small>}
      </dd>
    </div>
  );
}

function RankedBars({ title, rows }: { title: string; rows: { name: string; links: number }[] }) {
  const max = Math.max(1, ...rows.map((r) => r.links));
  return (
    <section class="ranked">
      <h3>{title}</h3>
      {rows.length ? (
        <ul>
          {rows.map((r) => (
            <li key={r.name}>
              <span class="rk-n">{r.name}</span>
              <span class="rk-v">{plural(r.links, "lien")}</span>
              <span class="rk-b">
                <i style={{ width: `${(100 * r.links) / max}%` }} />
              </span>
            </li>
          ))}
        </ul>
      ) : (
        <p class="hint">Rien pour l'instant.</p>
      )}
    </section>
  );
}

/** Où en est la bascule des abonnements vers le nouveau domaine. */
function Migration({ links, legacy }: { links: number; legacy: number }) {
  if (!links) return null;
  return (
    <section class="migration">
      <h3>Ancien domaine de l'API</h3>
      <div class="meter" aria-hidden="true">
        <i style={{ width: `${(100 * legacy) / links}%` }} />
      </div>
      <p>
        {legacy ? (
          <>
            <b>{plural(legacy, "lien actif", "liens actifs")}</b> sur {number.format(links)} (
            {pct(percent(legacy, links))}) passent encore par l'ancien domaine. Le retirer
            maintenant casserait ces abonnements.
          </>
        ) : (
          <>
            <b>Aucun lien actif</b> ne passe plus par l'ancien domaine. Attends quelques semaines
            à zéro, hors vacances, avant de le retirer.
          </>
        )}
      </p>
    </section>
  );
}

function DayTable({ days }: { days: Day[] }) {
  return (
    <details class="by-day">
      <summary>Tableau par jour</summary>
      <div class="scroll-x scroll-themed" tabIndex={0} role="region" aria-label="Tableau par jour">
        <table>
          <thead>
            <tr>
              {[
                "Jour",
                "Emplois du temps",
                "Liens actifs",
                "Nouveaux liens",
                "Lectures",
                "Aperçus",
                "Recherches",
                "Secours",
                "Erreurs",
                "Échecs Celcat",
              ].map((h) => (
                <th key={h} scope="col">
                  {h}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {[...days].reverse().map((d) => (
              <tr key={d.date}>
                <th scope="row">{dayMonth(d.date)}</th>
                {[
                  d.active_timetables,
                  d.active_links,
                  d.new_links,
                  d.reads,
                  d.previews,
                  d.searches,
                  d.stale,
                  d.errors,
                  d.celcat_errors,
                ].map((v, i) => (
                  <td key={i}>{number.format(v)}</td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </details>
  );
}

function Dashboard({ report, period }: { report: Report; period: number }) {
  const days = lastDays(report, period);
  const now = days[days.length - 1]!;
  const calls = sum(days, "celcat_ok") + sum(days, "celcat_errors");
  const reads = sum(days, "reads");
  const p95 = latency95(days, report.latency_bounds);
  const seconds = (ms: number) =>
    `${(ms / 1000).toLocaleString("fr-FR", { maximumFractionDigits: 2 })} s`;

  return (
    <>
      <h2 class="sr">Sur la période</h2>
      <dl class="tiles">
        <Tile label="Nouveaux liens" value={number.format(sum(days, "new_links"))} />
        <Tile label="Lectures par des agendas" value={number.format(reads)} />
        <Tile label="Recherches" value={number.format(sum(days, "searches"))} />
        <Tile label="Aperçus sur le site" value={number.format(sum(days, "previews"))} />
      </dl>

      <TimeChart
        title="Emplois du temps suivis et liens actifs"
        note={`Relus par un agenda dans les ${report.active_days} jours précédents.`}
        kind="line"
        days={days}
        series={[
          { label: "Emplois du temps", value: (d) => d.active_timetables, color: 1 },
          { label: "Liens actifs", value: (d) => d.active_links, color: 2 },
        ]}
      />
      <TimeChart
        title="Nouveaux liens par jour"
        kind="bars"
        days={days}
        series={[{ label: "Nouveaux liens", value: (d) => d.new_links, color: 1 }]}
      />

      <h2>
        Santé <em>du service</em>
      </h2>
      <dl class="tiles">
        <Tile
          label="Échecs de Celcat"
          value={pct(percent(sum(days, "celcat_errors"), calls))}
          detail={`sur ${plural(calls, "appel")}`}
        />
        <Tile
          label="Temps de réponse de Celcat"
          value={calls ? seconds(sum(days, "celcat_ms") / calls) : "—"}
          detail={
            p95 === null
              ? undefined
              : p95 === Infinity
                ? "95 % : plus de 20 s"
                : `95 % en moins de ${seconds(p95)}`
          }
        />
        <Tile
          label="Servis sans attendre Celcat"
          value={pct(percent(sum(days, "cache_hits"), reads))}
          detail="lectures depuis le cache"
        />
        <Tile
          label="Copies de secours servies"
          value={number.format(sum(days, "stale"))}
          detail={plural(sum(days, "errors"), "erreur renvoyée", "erreurs renvoyées")}
        />
      </dl>
      <TimeChart
        title="Échecs de Celcat par jour"
        kind="bars"
        days={days}
        series={[{ label: "Échecs", value: (d) => d.celcat_errors, color: 1 }]}
      />
      <DayTable days={days} />

      <h2>
        En ce moment <em>({report.active_days} derniers jours)</em>
      </h2>
      <Migration links={now.active_links} legacy={now.legacy_links} />
      <div class="pair">
        <RankedBars
          title="Applications d'agenda"
          rows={[...report.apps]
            .sort((a, b) => b.links - a.links)
            .map((a) => ({ name: APPS[a.app], links: a.links }))}
        />
        <RankedBars
          title="Établissements"
          rows={report.instances
            .slice(0, 10)
            .map((i) => ({ name: instanceName(i.instance), links: i.links }))}
        />
      </div>

      <h3 class="tt-h">Emplois du temps les plus suivis</h3>
      <p class="hint">
        Les liens d'un même groupe, d'une même salle ou d'une même matière sont regroupés, quels que
        soient leurs dates, leurs couleurs et leur nom.
      </p>
      {report.timetables.length ? (
        <div
          class="scroll-x scroll-themed"
          tabIndex={0}
          role="region"
          aria-label="Emplois du temps les plus suivis"
        >
          <table>
            <thead>
              <tr>
                <th scope="col">Emploi du temps</th>
                <th scope="col">Liens actifs</th>
                <th scope="col">Ancien domaine</th>
                <th scope="col">Applications</th>
                <th scope="col">Depuis</th>
              </tr>
            </thead>
            <tbody>
              {report.timetables.map((t) => (
                <tr key={`${t.instance}|${t.kind}|${t.resource}`}>
                  <th scope="row">
                    {t.resource}
                    <small>
                      {KINDS[t.kind]} · {instanceName(t.instance)}
                    </small>
                  </th>
                  <td>{number.format(t.links)}</td>
                  <td>{number.format(t.legacy)}</td>
                  <td class="txt">{t.apps.map((a) => APPS[a]).join(", ")}</td>
                  <td class="txt">{dayMonth(t.since)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ) : (
        <p>Aucun agenda n'a encore relu de lien.</p>
      )}
    </>
  );
}

export default function Stats() {
  const report = useSignal<Report | null>(null);
  const failed = useSignal(false);
  const period = useSignal(30);

  useEffect(() => {
    const load = async () => {
      try {
        const res = await fetch("/admin/stats.json");
        if (!res.ok) throw new Error();
        report.value = (await res.json()) as Report;
        failed.value = false;
      } catch {
        failed.value = true;
      }
    };
    void load();
    const timer = setInterval(load, 60_000);
    return () => clearInterval(timer);
  }, []);

  const r = report.value;
  const now = r && lastDays(r, 1)[0]!;
  return (
    <div class="page stats">
      <h1>
        Statistiques <em>d'utilisation</em>
      </h1>
      {failed.value && (
        <p class="stats-err" role="alert">
          Les statistiques ne se chargent pas. Recharge la page : ta connexion a peut-être expiré.
        </p>
      )}
      {!r && !failed.value && <p role="status">Chargement…</p>}
      {r && now && (
        <>
          <p class="hero-n">
            <b>{number.format(now.active_timetables)}</b>
            <span>
              {now.active_timetables > 1
                ? "emplois du temps suivis"
                : "emploi du temps suivi"}{" "}
              en ce moment, par {plural(now.active_links, "lien actif", "liens actifs")}.
            </span>
          </p>
          <p class="hint stats-note">
            C'est un minimum : deux étudiants qui ont le même groupe et les mêmes réglages partagent
            le même lien, et Google Agenda peut ne le lire qu'une fois pour tous. Aucune adresse IP
            n'est enregistrée. Les visites du site sont dans Umami.
          </p>
          <fieldset class="period">
            <legend class="sr">Période affichée</legend>
            <div class="seg seg-s">
              {PERIODS.map((p) => (
                <label key={p.days}>
                  <input
                    type="radio"
                    name="stats-period"
                    checked={period.value === p.days}
                    onChange={() => (period.value = p.days)}
                  />
                  <span>{p.label}</span>
                </label>
              ))}
            </div>
          </fieldset>
          <Dashboard report={r} period={period.value} />
        </>
      )}
    </div>
  );
}
