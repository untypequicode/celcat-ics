import { batch, useSignal } from "@preact/signals";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import { createForm, type PickedResource } from "../lib/form.ts";
import { createQuickPicks, type QuickPick } from "../lib/quickPicks.ts";
import { createSearch } from "../lib/search.ts";
import InstancePicker from "./InstancePicker.tsx";
import MoreOptions from "./MoreOptions.tsx";
import ResourceSearch from "./ResourceSearch.tsx";
import ResultCard from "./ResultCard.tsx";
import WeekPreview from "./WeekPreview.tsx";

function createStore() {
  const form = createForm();
  const quick = createQuickPicks(form);
  // Choix dans la recherche : retenu dans les récents de l'instance.
  const search = createSearch(form, (p) =>
    quick.remember({ type: form.resourceType.value, ...p }),
  );
  return { form, quick, search };
}

const reducedMotion = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
const scrollTo = (id: string) =>
  document
    .getElementById(id)
    ?.scrollIntoView({ behavior: reducedMotion() ? "auto" : "smooth", block: "start" });

function QuickPicks(props: {
  label: string;
  items: QuickPick[];
  onPick: (q: QuickPick) => void;
  onClear?: () => void;
}) {
  if (!props.items.length) return null;
  return (
    <ul class="chips" aria-label={props.label}>
      <li class="lbl-l" aria-hidden="true">
        {props.label}
      </li>
      {props.items.map((it) => (
        <li key={`${it.type}|${it.id}`}>
          <button type="button" class="chip" onClick={() => props.onPick(it)}>
            {it.label}
          </button>
        </li>
      ))}
      {props.onClear && (
        <li>
          <button
            type="button"
            class="textbtn"
            aria-label="Effacer les recherches récentes"
            onClick={props.onClear}
          >
            Effacer
          </button>
        </li>
      )}
    </ul>
  );
}

export default function Home() {
  const [{ form, quick, search }] = useState(createStore);
  const hero = useRef<HTMLDivElement>(null);
  const card = useRef<HTMLDivElement>(null);
  const more = useRef<HTMLDivElement>(null);

  const desk = useSignal(false);
  const moreOpen = useSignal(false);
  /** La carte (et l'aperçu) existent dès le premier choix ; elles restent ensuite montées pour pouvoir se replier. */
  const lastPicked = useSignal<PickedResource | null>(null);
  const cardOpen = useSignal(false);
  const pvWish = useSignal(false);
  /** Choix explicite de l'utilisateur pour l'aperçu (sinon : ouvert sur grand écran). */
  const userPv = useRef<boolean | null>(null);
  const pvOpen = cardOpen.value && pvWish.value;

  useEffect(() => {
    const stop = [search.connect(), quick.connect()];
    const mq = matchMedia("(min-width: 1024px)");
    const update = () => {
      desk.value = mq.matches;
      if (cardOpen.value && userPv.current === null) pvWish.value = mq.matches;
    };
    update();
    mq.addEventListener("change", update);
    return () => {
      stop.forEach((f) => f());
      mq.removeEventListener("change", update);
    };
  }, []);

  // ---- Glissement de la colonne (FLIP), coupé en mouvement réduit ----
  const before = useRef<number | null>(null);
  const settle = useRef<ReturnType<typeof setTimeout>>(undefined);
  function flip(change: () => void) {
    before.current = hero.current?.getBoundingClientRect().left ?? null;
    batch(change);
  }
  useLayoutEffect(() => {
    const first = before.current;
    before.current = null;
    if (first === null || !hero.current || !desk.value || reducedMotion()) return;
    const dx = first - hero.current.getBoundingClientRect().left;
    if (!dx) return;
    const zones = [hero.current, card.current, more.current].filter((z) => z !== null);
    for (const z of zones) {
      z.style.transition = "none";
      z.style.transform = `translateX(${dx}px)`;
    }
    void hero.current.offsetWidth;
    for (const z of zones) {
      z.style.transition = "transform .28s var(--ease)";
      z.style.transform = "";
    }
    // Un nouveau glissement annule la fin du précédent, sinon elle le couperait net.
    clearTimeout(settle.current);
    settle.current = setTimeout(() => zones.forEach((z) => (z.style.transition = "")), 320);
  }, [cardOpen.value, pvOpen]);

  const picked = form.picked.value;
  useEffect(() => {
    if (!picked) {
      if (cardOpen.value) flip(() => (cardOpen.value = false));
      return;
    }
    lastPicked.value = picked;
    // Une image d'écran avec la carte repliée, pour que son ouverture soit animée.
    const frame = requestAnimationFrame(() => {
      flip(() => {
        cardOpen.value = true;
        pvWish.value = userPv.current ?? desk.value;
      });
      if (!desk.value) setTimeout(() => scrollTo("card"), 120);
    });
    return () => cancelAnimationFrame(frame);
  }, [picked]);

  function togglePreview() {
    const open = !pvOpen;
    userPv.current = open;
    flip(() => (pvWish.value = open));
    if (open && !desk.value) setTimeout(() => scrollTo("pv"), 80);
  }

  function hidePreview() {
    userPv.current = false;
    flip(() => (pvWish.value = false));
    document.getElementById("pv-tog")?.focus();
  }

  function pickQuick(q: QuickPick) {
    batch(() => {
      form.resourceType.value = q.type;
      search.choose({ id: q.id, label: q.label, dept: q.sub });
    });
  }

  function changeResource() {
    search.clear();
    document.getElementById("q")?.focus();
    window.scrollTo({ top: 0, behavior: reducedMotion() ? "auto" : "smooth" });
  }

  function openPaste() {
    moreOpen.value = true;
    setTimeout(() => document.getElementById("paste")?.focus(), 60);
  }

  const recents = quick.recents.value;
  return (
    <div class={`layout${cardOpen.value ? " has" : ""}${pvOpen ? " pv-open" : ""}`}>
      {/* Contexte + grand champ */}
      <div ref={hero} class="z-hero">
        <h1 class="hero-h">
          Ton emploi du temps Celcat <em>dans Google Agenda, Apple ou Outlook</em>
        </h1>
        <div class="hx" inert={cardOpen.value}>
          <div class="hi">
            <p class="lead">
              Cherche ton groupe : ton emploi du temps Celcat devient un abonnement qui se met à
              jour tout seul. Tu vois ta semaine avant de l'ajouter.
            </p>
            <ul class="marks" aria-label="En bref">
              <li>Gratuit</li>
              <li>Sans compte</li>
              <li>Mis à jour tout seul</li>
            </ul>
          </div>
        </div>

        <div class="hx" inert={cardOpen.value}>
          <div class="hi">
            <InstancePicker baseUrl={form.baseUrl} />
          </div>
        </div>

        <ResourceSearch form={form} search={search} onOpenPaste={openPaste} />

        <div class="hx" inert={cardOpen.value}>
          <div class="hi">
            {recents.length ? (
              <QuickPicks
                label="Récemment"
                items={recents}
                onPick={pickQuick}
                onClear={quick.forget}
              />
            ) : (
              <QuickPicks
                label="Par exemple"
                items={quick.suggestions.value}
                onPick={pickQuick}
              />
            )}
            <p class="unofficial">
              Projet étudiant non officiel, sans lien avec l'université ni avec l'éditeur de
              Celcat.
            </p>
          </div>
        </div>
        <p class="sr" role="status" aria-live="polite">
          {picked ? `${picked.label} sélectionné. Ton lien est prêt.` : ""}
        </p>
      </div>

      {/* Carte de résultat */}
      <div ref={card} class="z-card">
        <div class={`reveal${cardOpen.value ? " open" : ""}`} inert={!cardOpen.value}>
          <div class="inner">
            {lastPicked.value && (
              <ResultCard
                form={form}
                picked={lastPicked.value}
                pvOpen={pvOpen}
                onChange={changeResource}
                onTogglePreview={togglePreview}
              />
            )}
          </div>
        </div>
      </div>

      {/* Aperçu de la semaine */}
      <div class="z-pv">
        <div class={`reveal pv-r${pvOpen ? " open" : ""}`} inert={!pvOpen}>
          <div class="inner">
            {lastPicked.value && (
              <WeekPreview
                url={form.previewUrl.value}
                from={form.bounds.value.from}
                to={form.bounds.value.to}
                colors={form.colors.value}
                open={pvOpen}
                onHide={hidePreview}
              />
            )}
          </div>
        </div>
      </div>

      {/* Plus d'options */}
      <div ref={more} class="z-more">
        <MoreOptions form={form} open={moreOpen} />
      </div>
    </div>
  );
}
