import { useSignal } from "@preact/signals";
import type { ComponentChildren } from "preact";
import { useEffect, useRef } from "preact/hooks";
import { formatNext } from "../lib/dates.ts";
import { loadIcsFeed } from "../lib/feed.ts";
import type { Form, PickedResource } from "../lib/form.ts";
import Icon from "./Icon.tsx";

interface AgendaLink {
  label: string;
  href: string;
  external: boolean;
}

// Apple d'abord sur iOS/macOS, Google ailleurs.
function agendaLinks(url: string, name: string): AgendaLink[] {
  const enc = encodeURIComponent(url);
  const google = {
    label: "Google Agenda",
    href: `https://calendar.google.com/calendar/render?cid=${enc}`,
    external: true,
  };
  const apple = {
    label: "Apple Calendrier",
    href: url.replace(/^https?:\/\//, "webcal://"),
    external: false,
  };
  const outlook = {
    label: "Outlook",
    href: `https://outlook.live.com/calendar/0/addfromweb?url=${enc}&name=${encodeURIComponent(name)}`,
    external: true,
  };
  const isApple = /iPhone|iPad|iPod|Macintosh|Mac OS X/.test(navigator.userAgent);
  return isApple ? [apple, google, outlook] : [google, apple, outlook];
}

type Check =
  | { state: "idle" | "loading" }
  | { state: "error"; message: string }
  | {
      state: "done";
      courses: number;
      allDay: number;
      next: string | null;
      stale: boolean;
      ageMinutes: number;
    };

/** « Vérifier » : compte les cours du flux avant l'abonnement. */
function Verify({ url }: { url: string }) {
  const check = useSignal<Check>({ state: "idle" });
  const latest = useRef(0);

  useEffect(() => {
    latest.current++;
    check.value = { state: "idle" };
  }, [url]);

  async function verify() {
    const turn = ++latest.current;
    const show = (c: Check) => turn === latest.current && (check.value = c);
    show({ state: "loading" });
    try {
      const feed = await loadIcsFeed(url, true);
      const timed = feed.events.filter((e) => !e.allDay);
      const next = timed.find((e) => e.startMs > Date.now());
      show({
        state: "done",
        courses: timed.length,
        allDay: feed.events.length - timed.length,
        next: next ? formatNext(next.startMs) : null,
        stale: feed.stale,
        ageMinutes: feed.ageMinutes,
      });
    } catch (e) {
      show({ state: "error", message: (e as Error).message });
    }
  }

  const c = check.value;
  const tone = c.state === "error" ? " bad" : c.state === "done" && c.courses > 0 ? " ok" : "";
  return (
    <div class="verify">
      <button
        type="button"
        class="textbtn"
        disabled={!url || c.state === "loading"}
        onClick={verify}
      >
        Vérifier
      </button>
      <p class={`vres${tone}`} role="status" aria-live="polite">
        {c.state === "idle" && "Compte les cours trouvés avant de t'abonner."}
        {c.state === "loading" && "Vérification…"}
        {c.state === "error" && (
          <>
            <Icon class="ic" name="alert" size={18} />
            {c.message}
          </>
        )}
        {c.state === "done" && (
          <>
            {c.courses > 0 ? (
              <>
                <Icon class="ic" name="check" size={18} />
                <strong>{c.courses} cours</strong> trouvés sur la période
                {c.allDay > 0 &&
                  ` (+ ${c.allDay} journée${c.allDay > 1 ? "s" : ""} de vacances ou d'événement)`}
                .{" "}
                {c.next && <span class="sub">Prochain cours : {c.next}</span>}
              </>
            ) : (
              <>
                <Icon class="ic" name="alert" size={18} />
                Aucun cours sur cette période. Vérifie l'identifiant : Celcat ne signale pas les
                ressources inconnues.
              </>
            )}
            {c.stale && (
              <span class="warn">
                Celcat ne répond pas : données de secours datant d'environ {c.ageMinutes} min.
              </span>
            )}
          </>
        )}
      </p>
    </div>
  );
}

function useCopy(url: string) {
  const state = useSignal<"" | "copied" | "failed">("");
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  useEffect(() => {
    state.value = "";
  }, [url]);

  async function copy() {
    clearTimeout(timer.current);
    try {
      await navigator.clipboard.writeText(url);
      state.value = "copied";
    } catch {
      // Presse-papiers indisponible (contexte non sécurisé, permissions...).
      state.value = "failed";
    }
    timer.current = setTimeout(() => (state.value = ""), 2500);
  }

  const copied = state.value === "copied";
  return {
    button: (
      <button type="button" class="btn" disabled={!url} onClick={copy}>
        <Icon name={copied ? "check" : "copy"} size={20} />
        {copied ? "Lien copié" : "Copier le lien"}
      </button>
    ),
    note: (
      <p class="copy-note" role="status" aria-live="polite">
        {copied && "Lien copié dans le presse-papiers."}
        {state.value === "failed" &&
          "Copie impossible ici : sélectionne le lien ci-dessous."}
      </p>
    ),
  };
}

interface Props {
  form: Form;
  picked: PickedResource;
  pvOpen: boolean;
  onChange: () => void;
  onTogglePreview: () => void;
}

export default function ResultCard({ form, picked, pvOpen, onChange, onTogglePreview }: Props) {
  const url = form.url.value;
  const rolling = form.rolling.value;
  const datesError = form.datesError.value;
  const [primary, ...others] = agendaLinks(url, form.calendarName.value || picked.label);
  const { button: copyButton, note: copyNote } = useCopy(url);
  const target = (l: AgendaLink) => ({
    href: url ? l.href : undefined,
    target: url && l.external ? "_blank" : undefined,
    rel: l.external ? "noopener" : undefined,
  });

  const period = (value: boolean, label: ComponentChildren) => (
    <label>
      <input
        type="radio"
        name="period"
        checked={rolling === value}
        onChange={() => (form.rolling.value = value)}
      />
      <span>{label}</span>
    </label>
  );
  const dateField = (id: string, label: string, value: Form["start"]) => (
    <div>
      <label class="lbl-s" for={id}>
        {label}
      </label>
      <input
        id={id}
        value={value.value}
        onInput={(e) => (value.value = e.currentTarget.value)}
        class="in mono"
        type="date"
        aria-invalid={datesError ? "true" : "false"}
        aria-describedby={datesError ? "d-err" : undefined}
      />
    </div>
  );

  return (
    <div class="card-wrap">
      <div id="card" class="card" tabIndex={-1} aria-labelledby="picked-name">
        <div class="picked">
          <div>
            <h2 id="picked-name">{picked.label}</h2>
            {picked.sub && <p>{picked.sub}</p>}
          </div>
          <button type="button" class="textbtn" onClick={onChange}>
            Changer
          </button>
        </div>

        <fieldset>
          <legend class="lbl-s">Période</legend>
          <div class="seg">
            {period(
              true,
              <>
                Glissante<em class="reco">Conseillé</em>
              </>,
            )}
            {period(false, "Dates précises")}
          </div>
          <p class="per-note">
            {rolling
              ? "La période glisse chaque jour, ton agenda reste à jour sans regénérer le lien."
              : "Dates figées : après la fin, ton agenda ne recevra plus de nouveaux cours."}
          </p>
          {!rolling && (
            <div class="dates">
              {dateField("d1", "Du", form.start)}
              {dateField("d2", "Au", form.end)}
              {datesError && (
                <p id="d-err" class="err dates-err">
                  <Icon name="alert" size={16} />
                  <span>{datesError}</span>
                </p>
              )}
            </div>
          )}
        </fieldset>

        <div class="actions">
          <a class="btn btn-cta" aria-disabled={url ? "false" : "true"} {...target(primary!)}>
            <Icon name="calendar-plus" size={24} />
            <span class="two">
              <b>Ajouter à mon agenda</b>
              <small>dans {primary!.label}</small>
            </span>
          </a>
          <p class="alt" aria-disabled={url ? "false" : "true"}>
            Ou dans{" "}
            {others.map((o) => (
              <a key={o.label} {...target(o)}>
                {o.label}
              </a>
            ))}
          </p>
          {copyButton}
          <button
            type="button"
            id="pv-tog"
            class="btn pv-tog"
            disabled={!url && !pvOpen}
            aria-expanded={pvOpen ? "true" : "false"}
            aria-controls="pv"
            onClick={onTogglePreview}
          >
            <Icon name="week" size={20} />
            {pvOpen ? "Masquer ma semaine" : "Voir ma semaine"}
          </button>
        </div>
        {copyNote}

        <Verify url={form.previewUrl.value} />
        {url && (
          <p class="url" title={url}>
            {url}
          </p>
        )}
      </div>
    </div>
  );
}
