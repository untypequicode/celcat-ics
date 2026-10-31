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

/**
 * État + logique du formulaire de génération de lien calendrier.
 * Centralise tout ce qui est partagé entre les étapes du formulaire et le
 * panneau de résultat, pour que les composants restent surtout présentatifs.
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

  const errors = computed(() => {
    const list: string[] = [];

    if (mode.value === "url") {
      if (!celcatUrl.value.trim()) list.push("Colle un lien Celcat.");
      else if (urlError.value) list.push(urlError.value);
    } else {
      if (!resourceId.value.trim())
        list.push(`Le champ « ${resourceTypeLabel.value} » est requis.`);
      if (!baseUrl.value.trim())
        list.push("L'URL de l'instance Celcat est requise.");
    }

    if (rolling.value) {
      const valid = (n: number) => Number.isInteger(n) && n >= 0 && n <= MAX_RANGE_DAYS;
      if (!valid(pastDays.value) || !valid(futureDays.value))
        list.push(`Les jours passés et à venir doivent être compris entre 0 et ${MAX_RANGE_DAYS}.`);
      else if (pastDays.value + futureDays.value > MAX_RANGE_DAYS)
        list.push(`La période ne peut pas dépasser ${MAX_RANGE_DAYS} jours.`);
    } else {
      if (!start.value) list.push("La date de début est requise.");
      if (!end.value) list.push("La date de fin est requise.");
      if (start.value && end.value && end.value < start.value) {
        list.push("La date de fin doit être postérieure ou égale à la date de début.");
      } else if (start.value && end.value) {
        const days = (Date.parse(end.value) - Date.parse(start.value)) / 86_400_000;
        if (days > MAX_RANGE_DAYS)
          list.push(`La période ne peut pas dépasser ${MAX_RANGE_DAYS} jours.`);
      }
    }

    return list;
  });

  const canGenerate = computed(
    () =>
      errors.value.length === 0 &&
      !!resourceId.value.trim() &&
      !!baseUrl.value.trim(),
  );

  const attempted = ref(false);
  const generatedUrl = ref("");
  const copied = ref(false);

  const useCustomColors = ref(false);
  const customColors = ref(JSON.parse(JSON.stringify(DEFAULT_COLORS)));

  function generate() {
    attempted.value = true;
    copied.value = false;

    if (!canGenerate.value) {
      generatedUrl.value = "";
      return;
    }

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
    if (useCustomColors.value) {
        const colorMap: Record<string, string> = {};
        for (const item of customColors.value) {
          const typeStr = item.type.trim();
          if (typeStr) colorMap[typeStr] = item.color;
        }
        params.set("colors", JSON.stringify(colorMap));
      }

    generatedUrl.value = `${apiBaseUrl.value}/calendar.ics?${params.toString()}`;
  }

  async function copyLink() {
    if (!generatedUrl.value) return;
    try {
      await navigator.clipboard.writeText(generatedUrl.value);
      copied.value = true;
      setTimeout(() => (copied.value = false), 2000);
    } catch {
      // Presse-papiers indisponible (contexte non sécurisé, permissions...) : on ignore.
    }
  }

  return {
    mode,
    celcatUrl,
    baseUrl,
    resourceType,
    resourceId,
    resourceTypeLabel,
    urlError,
    detected,
    start,
    end,
    rolling,
    pastDays,
    futureDays,
    calendarName,
    cookie,
    showAdvanced,
    errors,
    canGenerate,
    attempted,
    generatedUrl,
    copied,
    generate,
    copyLink,
    useCustomColors,
    customColors,
  };
}
