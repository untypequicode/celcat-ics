/** Instance Celcat utilisée par défaut : celle sur laquelle le site est développé et testé. */
export const DEFAULT_BASE_URL = "https://celcat.u-bordeaux.fr/calendar";

/** Noms lisibles des instances connues (hôte → établissement). */
const KNOWN: Record<string, string> = {
  "celcat.u-bordeaux.fr": "Université de Bordeaux",
};

/**
 * Ramène ce que l'utilisateur colle (adresse de base, page de l'emploi du temps,
 * lien complet vers une ressource) à l'adresse de base de l'instance, ex.
 * « https://celcat.x.fr/calendar/cal?vt=…&fid0=… » → « https://celcat.x.fr/calendar ».
 * Renvoie "" si ce n'est pas une adresse http(s).
 */
export function normalizeBaseUrl(raw: string): string {
  let url: URL;
  try {
    url = new URL(raw.trim());
  } catch {
    return "";
  }
  if (url.protocol !== "https:" && url.protocol !== "http:") return "";
  const segments = url.pathname.split("/").filter(Boolean);
  const cal = segments.findIndex((s) => s.toLowerCase() === "calendar");
  let path: string;
  if (cal >= 0) {
    path = "/" + segments.slice(0, cal + 1).join("/");
  } else {
    path = url.pathname.replace(/\/cal\/?$/i, "").replace(/\/+$/, "");
  }
  return `${url.origin}${path}`;
}

/** « de l'Université de Bordeaux » pour une instance connue, sinon l'hôte. */
export function instanceLabel(baseUrl: string): { prefix: string; name: string } {
  let host = baseUrl;
  try {
    host = new URL(baseUrl).host;
  } catch {
    /* adresse en cours de saisie */
  }
  const known = KNOWN[host];
  return known ? { prefix: "de l'", name: known } : { prefix: ": ", name: host };
}
