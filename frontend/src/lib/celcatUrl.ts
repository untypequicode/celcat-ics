export type ResourceType = "group" | "module" | "room";

const RESOURCE_TYPES: readonly string[] = ["group", "module", "room"];

export function isResourceType(v: unknown): v is ResourceType {
  return typeof v === "string" && RESOURCE_TYPES.includes(v);
}

export interface CelcatLink {
  baseUrl: string;
  resourceType: ResourceType;
  resourceId: string;
}

/**
 * Lit un lien copié depuis Celcat, ex. :
 * https://celcat.u-bordeaux.fr/calendar/cal?vt=agendaWeek&et=room&fid0=A22%2F%20Salle%20201
 */
export function parseCelcatUrl(raw: string): { link: CelcatLink | null; error: string } {
  if (!raw.trim()) return { link: null, error: "" };
  let url: URL;
  try {
    url = new URL(raw.trim());
  } catch {
    return { link: null, error: "Ce n'est pas une URL valide." };
  }
  if (url.protocol !== "https:" && url.protocol !== "http:")
    return { link: null, error: "Ce n'est pas une URL valide." };
  const resourceId = url.searchParams.get("fid0");
  if (!resourceId)
    return {
      link: null,
      error: "Impossible de trouver la ressource (paramètre 'fid0') dans ce lien.",
    };
  const type = url.searchParams.get("et");
  return {
    link: {
      // « https://…/calendar/cal?… » → « https://…/calendar »
      baseUrl: url.origin + url.pathname.replace(/\/cal\/?$/i, ""),
      resourceType: isResourceType(type) ? type : "group",
      resourceId,
    },
    error: "",
  };
}
