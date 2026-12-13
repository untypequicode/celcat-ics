import type { ResourceType } from "~/composables/useCelcatUrlParser";
import { DEFAULT_COLORS } from "~/utils/defaultColors";

export type SourceMode = "url" | "manual";

const DEFAULT_BASE_URL = "https://celcat.u-bordeaux.fr/calendar";

const RESOURCE_TYPE_LABELS: Record<ResourceType, string> = {
  group: "Groupe",
  module: "Matière",
  room: "Salle",
};

function toLocalIso(date: Date): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

function todayIso(): string {
  return toLocalIso(new Date());
}

function defaultEndIso(): string {
  const date = new Date();
  date.setDate(date.getDate() + 90);
  return toLocalIso(date);
}

const MAX_RANGE_DAYS = 400;

export interface PickedResource {
  id: string;
  label: string;
  sub: string | null;
}

function isHttpUrl(raw: string): boolean {
  try {
    const u = new URL(raw.trim());
    return u.protocol === "http:" || u.protocol === "https:";
  } catch {
    return false;
  }
}

/**
 * État + logique du formulaire de génération de lien calendrier.
 * Le lien est un calcul dérivé de l'état : il se met à jour en direct,
 * sans bouton « Générer ». Les erreurs sont portées par champ.
 */
export function useCalendarForm() {
  const config = useRuntimeConfig();
  const apiBaseUrl = computed(() =>
    String(config.public.apiBaseUrl).replace(/\/$/, ""),
  );
  const { parse } = useCelcatUrlParser();

  const mode = ref<SourceMode>("manual");

  // Source
  const celcatUrl = ref("");
  const baseUrl = ref(DEFAULT_BASE_URL);
  const resourceType = ref<ResourceType>("group");
  const resourceId = ref("");
  const urlError = ref("");
  const detected = ref<{
    baseUrl: string;
    resourceType: ResourceType;
    resourceId: string;
  } | null>(null);
  /** Ressource choisie (recherche ou lien collé) : affichée dans la carte. */
  const picked = ref<PickedResource | null>(null);

  function pick(resource: PickedResource) {
    picked.value = resource;
    resourceId.value = resource.id;
    mode.value = "manual";
  }

  function unpick() {
    picked.value = null;
    resourceId.value = "";
  }

  watch(celcatUrl, (raw) => {
    const result = parse(raw);
    urlError.value = result.error ?? "";
    detected.value = result.data
      ? {
          baseUrl: result.data.baseUrl,
          resourceType: result.data.resourceType,
          resourceId: result.data.resourceId,
        }
      : null;
    if (result.data) {
      baseUrl.value = result.data.baseUrl;
      resourceType.value = result.data.resourceType;
      resourceId.value = result.data.resourceId;
      mode.value = "url";
      let host: string = result.data.baseUrl;
      try {
        host = new URL(result.data.baseUrl).host;
      } catch {
        /* garde l'URL brute */
      }
      picked.value = {
        id: result.data.resourceId,
        label: result.data.resourceId,
        sub: `Depuis ton lien Celcat · ${host}`,
      };
    }
  });

  // Période (toujours requise, quel que soit le mode)
  const rolling = ref(true);
  const pastDays = ref(14);
  const futureDays = ref(120);
  const start = ref(todayIso());
  const end = ref(defaultEndIso());

  // Options avancées
  const calendarName = ref("");
  const cookie = ref("");
  const showAdvanced = ref(false);

  const resourceTypeLabel = computed(
    () => RESOURCE_TYPE_LABELS[resourceType.value],
  );

  // ---- Erreurs par champ ----
  const pasteError = computed(() =>
    celcatUrl.value.trim() ? urlError.value : "",
  );

  const baseUrlError = computed(() => {
    if (!baseUrl.value.trim()) return "L'URL de l'instance Celcat est requise.";
    if (!isHttpUrl(baseUrl.value))
      return "Cette adresse n'est pas valide : elle doit commencer par https://.";
    return "";
  });

  const daysError = computed(() => {
    if (!rolling.value) return "";
    const valid = (n: number) =>
      Number.isInteger(n) && n >= 0 && n <= MAX_RANGE_DAYS;
    if (!valid(pastDays.value) || !valid(futureDays.value))
      return `Les jours passés et à venir doivent être compris entre 0 et ${MAX_RANGE_DAYS}.`;
    if (pastDays.value + futureDays.value > MAX_RANGE_DAYS)
      return `La période ne peut pas dépasser ${MAX_RANGE_DAYS} jours.`;
    return "";
  });

  const datesError = computed(() => {
    if (rolling.value) return "";
    if (!start.value) return "La date de début est requise.";
    if (!end.value) return "La date de fin est requise.";
    if (end.value < start.value)
      return "La date de fin doit être postérieure ou égale à la date de début.";
    const days = (Date.parse(end.value) - Date.parse(start.value)) / 86_400_000;
    if (days > MAX_RANGE_DAYS)
      return `La période ne peut pas dépasser ${MAX_RANGE_DAYS} jours.`;
    return "";
  });

  const errors = computed(() =>
    [pasteError.value, baseUrlError.value, daysError.value, datesError.value].filter(
      Boolean,
    ),
  );

  const canGenerate = computed(
    () => errors.value.length === 0 && !!resourceId.value.trim(),
  );

  const copied = ref(false);
  const copyFailed = ref(false);

  const useCustomColors = ref(false);
  const customColors = ref<{ type: string; color: string }[]>(
    JSON.parse(JSON.stringify(DEFAULT_COLORS)),
  );

  function buildUrl(withColors: boolean): string {
    const params = new URLSearchParams();
    params.set("resource_type", resourceType.value);
    // Pas de trim : certains identifiants Celcat se terminent par un espace significatif.
    params.set("resource_id", resourceId.value);
    if (rolling.value) {
      params.set("past_days", String(pastDays.value));
      params.set("future_days", String(futureDays.value));
    } else {
      params.set("start", start.value);
      params.set("end", end.value);
    }
    if (baseUrl.value.trim()) params.set("base_url", baseUrl.value.trim());
    if (calendarName.value.trim())
      params.set("calendar_name", calendarName.value.trim());
    if (cookie.value.trim()) params.set("cookie", cookie.value.trim());
    if (withColors && useCustomColors.value) {
      const colorMap: Record<string, string> = {};
      for (const item of customColors.value) {
        const typeStr = item.type.trim();
        if (typeStr) colorMap[typeStr] = item.color;
      }
      params.set("colors", JSON.stringify(colorMap));
    }
    return `${apiBaseUrl.value}/calendar.ics?${params.toString()}`;
  }

  /** Lien d'abonnement (vide tant que le formulaire est invalide). */
  const generatedUrl = computed(() => (canGenerate.value ? buildUrl(true) : ""));
  /**
   * Même lien sans les couleurs : elles ne changent pas les cours, donc
   * l'aperçu garde sa requête (et son cache) quand on recolore.
   */
  const previewUrl = computed(() => (canGenerate.value ? buildUrl(false) : ""));

  let copyTimer: ReturnType<typeof setTimeout> | undefined;
  async function copyLink() {
    if (!generatedUrl.value) return;
    clearTimeout(copyTimer);
    try {
      await navigator.clipboard.writeText(generatedUrl.value);
      copied.value = true;
      copyFailed.value = false;
    } catch {
      // Presse-papiers indisponible (contexte non sécurisé, permissions...).
      copied.value = false;
      copyFailed.value = true;
    }
    copyTimer = setTimeout(() => {
      copied.value = false;
      copyFailed.value = false;
    }, 2500);
  }

  watch(generatedUrl, () => {
    copied.value = false;
    copyFailed.value = false;
  });

  return {
    mode,
    celcatUrl,
    baseUrl,
    resourceType,
    resourceId,
    resourceTypeLabel,
    urlError,
    detected,
    picked,
    pick,
    unpick,
    start,
    end,
    rolling,
    pastDays,
    futureDays,
    calendarName,
    cookie,
    showAdvanced,
    errors,
    pasteError,
    baseUrlError,
    daysError,
    datesError,
    canGenerate,
    generatedUrl,
    previewUrl,
    copied,
    copyFailed,
    copyLink,
    useCustomColors,
    customColors,
  };
}
