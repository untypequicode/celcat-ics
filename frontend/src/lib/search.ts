import { batch, computed, effect, signal } from "@preact/signals";
import type { Form, PickedResource } from "./form.ts";

interface Resource {
  id: string;
  label: string;
  dept: string | null;
}

/** Recherche de ressources : saisie, résultats et sélection au clavier. */
export function createSearch(form: Form, onSelect: (p: PickedResource) => void) {
  const query = signal("");
  const results = signal<Resource[]>([]);
  const loading = signal(false);
  const failed = signal(false);
  const open = signal(false);
  const active = signal(-1);
  /** Dernière requête terminée : évite d'afficher « aucun résultat » avant la réponse. */
  const settledFor = signal("");
  const live = signal("");

  let timer: ReturnType<typeof setTimeout> | undefined;
  let controller: AbortController | undefined;

  function stop() {
    clearTimeout(timer);
    controller?.abort();
    loading.value = false;
  }

  async function run() {
    stop();
    const term = query.value.trim();
    failed.value = false;
    if (term.length < 2) {
      results.value = [];
      open.value = false;
      live.value = "";
      return;
    }
    const mine = (controller = new AbortController());
    loading.value = true;
    try {
      const params = new URLSearchParams({
        resource_type: form.resourceType.value,
        q: term,
        base_url: form.baseUrl.value,
      });
      const res = await fetch(`/resources?${params}`, { signal: mine.signal });
      if (!res.ok) throw new Error();
      const found = ((await res.json()) as { results: Resource[] }).results;
      if (mine.signal.aborted) return;
      batch(() => {
        results.value = found;
        settledFor.value = term;
        active.value = found.length ? 0 : -1;
        open.value = found.length > 0;
        live.value = found.length
          ? `${found.length} ${found.length > 1 ? "résultats" : "résultat"}`
          : "Aucun résultat";
        loading.value = false;
      });
    } catch {
      if (mine.signal.aborted) return;
      batch(() => {
        results.value = [];
        failed.value = true;
        open.value = false;
        live.value = "Recherche indisponible";
        loading.value = false;
      });
    }
  }

  return {
    query,
    results,
    loading,
    failed,
    open,
    active,
    live,
    showList: computed(() => open.value && results.value.length > 0),
    showEmpty: computed(
      () =>
        !form.picked.value &&
        !loading.value &&
        !failed.value &&
        query.value.trim().length >= 2 &&
        settledFor.value === query.value.trim() &&
        results.value.length === 0,
    ),
    run,
    /** Saisie au clavier. */
    type(value: string) {
      query.value = value;
      form.picked.value = null;
      clearTimeout(timer);
      if (value.trim().length < 2) void run();
      else timer = setTimeout(run, 250);
    },
    choose(item: Resource) {
      const p = { id: item.id, label: item.label, sub: item.dept };
      form.picked.value = p;
      onSelect(p);
    },
    clear() {
      stop();
      batch(() => {
        form.picked.value = null;
        query.value = "";
        results.value = [];
        open.value = false;
        failed.value = false;
        live.value = "";
      });
    },
    move(i: number) {
      const n = results.value.length;
      if (n) active.value = (i + n) % n;
    },
    /** Suit le formulaire : ressource choisie ailleurs, autre type ou autre instance. */
    connect() {
      const showPicked = effect(() => {
        const p = form.picked.value;
        if (!p) return;
        stop();
        query.value = p.label;
        results.value = [];
        open.value = false;
        failed.value = false;
      });
      let first = true;
      const searchAgain = effect(() => {
        void form.resourceType.value;
        void form.baseUrl.value;
        if (first) return void (first = false);
        results.value = [];
        settledFor.value = "";
        if (!form.picked.peek() && query.peek().trim().length >= 2) void run();
      });
      return () => {
        showPicked();
        searchAgain();
        stop();
      };
    },
  };
}

export type Search = ReturnType<typeof createSearch>;
