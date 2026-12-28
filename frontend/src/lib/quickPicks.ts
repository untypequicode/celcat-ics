import { effect, signal } from "@preact/signals";
import { isResourceType, type ResourceType } from "./celcatUrl.ts";
import type { Form } from "./form.ts";
import { normalizeBaseUrl } from "./instances.ts";

/** Une ressource que l'on peut re-choisir d'un clic, sans passer par la recherche. */
export interface QuickPick {
  type: ResourceType;
  id: string;
  label: string;
  sub: string | null;
}

const MAX_RECENTS = 4;

function isQuickPick(v: unknown): v is QuickPick {
  if (!v || typeof v !== "object") return false;
  const o = v as Record<string, unknown>;
  return (
    typeof o["id"] === "string" &&
    o["id"].trim() !== "" &&
    typeof o["label"] === "string" &&
    isResourceType(o["type"]) &&
    (o["sub"] === null || typeof o["sub"] === "string")
  );
}

const storageKey = (baseUrl: string) => `celcat-ics:recents:${normalizeBaseUrl(baseUrl)}`;

function readRecents(baseUrl: string): QuickPick[] {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(storageKey(baseUrl)) ?? "[]");
    return Array.isArray(saved) ? saved.filter(isQuickPick).slice(0, MAX_RECENTS) : [];
  } catch {
    // Stockage indisponible (navigation privée) ou contenu illisible.
    return [];
  }
}

function writeRecents(baseUrl: string, list: QuickPick[]) {
  try {
    if (list.length) localStorage.setItem(storageKey(baseUrl), JSON.stringify(list));
    else localStorage.removeItem(storageKey(baseUrl));
  } catch {
    /* quota ou stockage bloqué : les récents sont facultatifs */
  }
}

/**
 * Dernières ressources choisies sur l'instance courante (localStorage, 4 au plus), puis, à
 * défaut, quelques suggestions tirées de cette instance Celcat.
 */
export function createQuickPicks({ baseUrl, resourceType }: Form) {
  const recents = signal<QuickPick[]>([]);
  const suggestions = signal<QuickPick[]>([]);

  async function suggest(base: string, type: ResourceType, abort: AbortSignal) {
    try {
      const params = new URLSearchParams({ resource_type: type, base_url: base, count: "3" });
      const res = await fetch(`/resources/sample?${params}`, { signal: abort });
      if (!res.ok) return;
      const { results } = (await res.json()) as {
        results: { id: string; label: string; dept: string | null }[];
      };
      suggestions.value = results
        .map((r) => ({ type, id: r.id, label: r.label, sub: r.dept }))
        .filter(isQuickPick);
    } catch {
      /* facultatif : ni erreur ni indicateur de chargement */
    }
  }

  return {
    recents,
    suggestions,
    remember(pick: QuickPick) {
      const others = readRecents(baseUrl.value).filter(
        (r) => r.type !== pick.type || r.id !== pick.id,
      );
      recents.value = [pick, ...others].slice(0, MAX_RECENTS);
      writeRecents(baseUrl.value, recents.value);
    },
    forget() {
      writeRecents(baseUrl.value, []);
      recents.value = [];
    },
    /** À appeler dans le navigateur : le HTML construit ne dépend ni du stockage ni de Celcat. */
    connect() {
      const load = effect(() => void (recents.value = readRecents(baseUrl.value)));
      const fetchSome = effect(() => {
        const [base, type] = [normalizeBaseUrl(baseUrl.value), resourceType.value];
        suggestions.value = [];
        if (recents.value.length || !base) return;
        const abort = new AbortController();
        const timer = setTimeout(() => void suggest(base, type, abort.signal), 300);
        return () => {
          clearTimeout(timer);
          abort.abort();
        };
      });
      return () => {
        load();
        fetchSome();
      };
    },
  };
}
