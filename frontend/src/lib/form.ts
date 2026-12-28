import { batch, computed, signal } from "@preact/signals";
import { parseCelcatUrl, type ResourceType } from "./celcatUrl.ts";
import type { ColorRow } from "./courseColors.ts";
import { addDays, diffDays, todayParis, type Ymd } from "./dates.ts";
import { DEFAULT_COLORS } from "./defaultColors.ts";
import { DEFAULT_BASE_URL } from "./instances.ts";

/** Même limite que le serveur (MAX_RANGE_CAP_DAYS). */
export const MAX_RANGE_DAYS = 366;

export interface PickedResource {
  /** Identifiant exact : certains se terminent par un espace significatif. */
  id: string;
  label: string;
  sub: string | null;
}

/** Nombre de jours saisi, ou `null` si ce n'est pas un entier accepté. */
function parseDays(raw: string): number | null {
  const n = /^\s*\d{1,4}\s*$/.test(raw) ? Number(raw) : NaN;
  return n >= 0 && n <= MAX_RANGE_DAYS ? n : null;
}

export const defaultColors = (): ColorRow[] => DEFAULT_COLORS.map((c) => ({ ...c }));

/**
 * État du formulaire. Le lien d'abonnement en est dérivé : il se met à jour en
 * direct, sans bouton « Générer ». Les erreurs sont portées par champ.
 */
export function createForm() {
  const baseUrl = signal(DEFAULT_BASE_URL);
  const resourceType = signal<ResourceType>("group");
  const picked = signal<PickedResource | null>(null);
  const celcatUrl = signal("");
  const rolling = signal(true);
  const pastDays = signal("14");
  const futureDays = signal("120");
  const start = signal<Ymd>(todayParis());
  const end = signal<Ymd>(addDays(todayParis(), 90));
  const calendarName = signal("");
  const useColors = signal(false);
  const colors = signal<ColorRow[]>(defaultColors());

  const pasted = computed(() => parseCelcatUrl(celcatUrl.value));

  function paste(raw: string) {
    celcatUrl.value = raw.trim();
    const { link } = pasted.value;
    if (!link) return;
    batch(() => {
      baseUrl.value = link.baseUrl;
      resourceType.value = link.resourceType;
      picked.value = {
        id: link.resourceId,
        label: link.resourceId,
        sub: `Depuis ton lien Celcat · ${new URL(link.baseUrl).host}`,
      };
    });
  }

  const daysError = computed(() => {
    if (!rolling.value) return "";
    const [past, future] = [parseDays(pastDays.value), parseDays(futureDays.value)];
    if (past === null || future === null)
      return `Les jours passés et à venir doivent être compris entre 0 et ${MAX_RANGE_DAYS}.`;
    if (past + future > MAX_RANGE_DAYS)
      return `La période ne peut pas dépasser ${MAX_RANGE_DAYS} jours.`;
    return "";
  });

  const datesError = computed(() => {
    if (rolling.value) return "";
    if (!start.value) return "La date de début est requise.";
    if (!end.value) return "La date de fin est requise.";
    if (end.value < start.value)
      return "La date de fin doit être postérieure ou égale à la date de début.";
    if (diffDays(start.value, end.value) > MAX_RANGE_DAYS)
      return `La période ne peut pas dépasser ${MAX_RANGE_DAYS} jours.`;
    return "";
  });

  function buildUrl(withColors: boolean): string {
    const id = picked.value?.id ?? "";
    if (!id.trim() || pasted.value.error || daysError.value || datesError.value) return "";
    const params = new URLSearchParams({ resource_type: resourceType.value, resource_id: id });
    if (rolling.value) {
      params.set("past_days", String(parseDays(pastDays.value)));
      params.set("future_days", String(parseDays(futureDays.value)));
    } else {
      params.set("start", start.value);
      params.set("end", end.value);
    }
    params.set("base_url", baseUrl.value);
    if (calendarName.value.trim()) params.set("calendar_name", calendarName.value.trim());
    if (withColors && useColors.value) {
      const rows = colors.value.filter((c) => c.type.trim());
      const map = Object.fromEntries(rows.map((c) => [c.type.trim(), c.color]));
      params.set("colors", JSON.stringify(map));
    }
    return `${location.origin}/calendar.ics?${params}`;
  }

  return {
    baseUrl,
    resourceType,
    picked,
    celcatUrl,
    rolling,
    pastDays,
    futureDays,
    start,
    end,
    calendarName,
    useColors,
    colors,
    pasted,
    paste,
    daysError,
    datesError,
    /** Lien d'abonnement (vide tant que le formulaire est invalide). */
    url: computed(() => buildUrl(true)),
    /**
     * Même lien sans les couleurs : elles ne changent pas les cours, donc
     * l'aperçu garde sa requête (et son cache) quand on recolore.
     */
    previewUrl: computed(() => buildUrl(false)),
    /** Bornes de la période demandée. */
    bounds: computed<{ from: Ymd; to: Ymd }>(() => {
      const today = todayParis();
      if (!rolling.value) return { from: start.value || today, to: end.value || today };
      return {
        from: addDays(today, -(parseDays(pastDays.value) ?? 14)),
        to: addDays(today, parseDays(futureDays.value) ?? 120),
      };
    }),
  };
}

export type Form = ReturnType<typeof createForm>;
