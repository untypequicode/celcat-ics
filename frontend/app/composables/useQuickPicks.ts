import type { ResourceType } from "~/composables/useCelcatUrlParser";

/** Une ressource que l'on peut re-choisir d'un clic, sans passer par la recherche. */
export interface QuickPick {
  type: ResourceType;
  id: string;
  label: string;
  sub: string | null;
}

const RECENTS_KEY = "celcat-ics:recents:";
const MAX_RECENTS = 4;
const TYPES: ResourceType[] = ["group", "room", "module"];

function isQuickPick(v: unknown): v is QuickPick {
  if (!v || typeof v !== "object") return false;
  const o = v as Record<string, unknown>;
  return (
    typeof o.id === "string" &&
    o.id.trim() !== "" &&
    typeof o.label === "string" &&
    TYPES.includes(o.type as ResourceType) &&
    (o.sub === null || typeof o.sub === "string")
  );
}

function storageKey(baseUrl: string): string | null {
  const base = normalizeBaseUrl(baseUrl);
  return base ? RECENTS_KEY + base : null;
}

function readRecents(baseUrl: string): QuickPick[] {
  const key = storageKey(baseUrl);
  if (!key) return [];
  try {
    const parsed: unknown = JSON.parse(localStorage.getItem(key) ?? "[]");
    return Array.isArray(parsed)
      ? parsed.filter(isQuickPick).slice(0, MAX_RECENTS)
      : [];
  } catch {
    // Stockage indisponible (navigation privée) ou contenu illisible.
    return [];
  }
}

function writeRecents(baseUrl: string, list: QuickPick[]) {
  const key = storageKey(baseUrl);
  if (!key) return;
  try {
    if (list.length) localStorage.setItem(key, JSON.stringify(list));
    else localStorage.removeItem(key);
  } catch {
    /* quota ou stockage bloqué : les récents sont facultatifs */
  }
}

/**
 * Dernières ressources choisies sur l'instance courante (localStorage, 4 au plus, la plus
 * récente d'abord), puis, à défaut, quelques suggestions tirées de cette instance Celcat.
 * Tout est chargé côté client après le montage : le HTML rendu ne dépend ni du stockage ni de Celcat.
 */
export function useQuickPicks(
  baseUrl: Ref<string>,
  resourceType: Ref<ResourceType>,
) {
  const config = useRuntimeConfig();
  const apiBaseUrl = String(config.public.apiBaseUrl).replace(/\/$/, "");

  const mounted = ref(false);
  const recents = ref<QuickPick[]>([]);
  const suggestions = ref<QuickPick[]>([]);

  function reload() {
    recents.value = readRecents(baseUrl.value);
  }

  function remember(pick: QuickPick) {
    const next = [
      pick,
      ...readRecents(baseUrl.value).filter(
        (r) => !(r.type === pick.type && r.id === pick.id),
      ),
    ].slice(0, MAX_RECENTS);
    writeRecents(baseUrl.value, next);
    recents.value = next;
  }

  function clearRecents() {
    writeRecents(baseUrl.value, []);
    recents.value = [];
  }

  let timer: ReturnType<typeof setTimeout> | undefined;
  let controller: AbortController | undefined;

  async function fetchSuggestions(base: string, type: ResourceType) {
    controller = new AbortController();
    try {
      const params = new URLSearchParams({
        resource_type: type,
        base_url: base,
        count: "3",
      });
      const res = await fetch(`${apiBaseUrl}/resources/sample?${params}`, {
        signal: controller.signal,
      });
      if (!res.ok) return;
      const data = (await res.json()) as {
        results?: { id: string; label: string; dept: string | null }[];
      };
      suggestions.value = (data.results ?? [])
        .map((r) => ({ type, id: r.id, label: r.label, sub: r.dept ?? null }))
        .filter(isQuickPick);
    } catch {
      /* facultatif : ni erreur ni indicateur de chargement */
    }
  }

  // Les suggestions n'ont de sens que sans récents ; elles suivent le type choisi et l'instance.
  watch(
    [mounted, baseUrl, resourceType, () => recents.value.length],
    ([ready, base, type, nbRecents]) => {
      clearTimeout(timer);
      controller?.abort();
      suggestions.value = [];
      const normalized = normalizeBaseUrl(base);
      if (!ready || nbRecents > 0 || !normalized) return;
      timer = setTimeout(() => void fetchSuggestions(normalized, type), 300);
    },
  );
  watch(baseUrl, reload);

  onMounted(() => {
    reload();
    mounted.value = true;
  });
  onBeforeUnmount(() => {
    clearTimeout(timer);
    controller?.abort();
  });

  return { recents, suggestions, remember, clearRecents };
}
