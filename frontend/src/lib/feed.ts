import { parseIcs, type IcsEvent } from "./ics.ts";

export interface IcsFeed {
  events: IcsEvent[];
  /** Le serveur a envoyé sa copie de secours (Celcat injoignable). */
  stale: boolean;
  ageMinutes: number;
}

const TTL_MS = 5 * 60_000;
const MAX_ENTRIES = 8;
const cache = new Map<string, { at: number; done: boolean; promise: Promise<IcsFeed> }>();

async function fetchFeed(url: string): Promise<IcsFeed> {
  let res: Response;
  try {
    res = await fetch(url, { signal: AbortSignal.timeout(45_000) });
  } catch {
    throw new Error("Le serveur est injoignable.");
  }
  const body = await res.text();
  if (!res.ok) throw new Error(body.trim().slice(0, 200) || `Erreur ${res.status}`);
  return {
    events: parseIcs(body),
    stale: res.headers.get("x-cache") === "STALE",
    ageMinutes: Math.round(Number(res.headers.get("x-data-age") ?? 0) / 60),
  };
}

/** Une seule requête par URL (aperçu et bouton « Vérifier » partagent le même résultat). */
export function loadIcsFeed(url: string, force = false): Promise<IcsFeed> {
  const hit = cache.get(url);
  if (!force && hit && Date.now() - hit.at < TTL_MS) return hit.promise;

  const entry = { at: Date.now(), done: false, promise: fetchFeed(url) };
  cache.set(url, entry);
  entry.promise.then(
    () => (entry.done = true),
    () => cache.get(url) === entry && cache.delete(url),
  );
  for (const old of cache.keys()) {
    if (cache.size <= MAX_ENTRIES) break;
    cache.delete(old);
  }
  return entry.promise;
}

export function hasFreshIcsFeed(url: string): boolean {
  const hit = cache.get(url);
  return !!hit && hit.done && Date.now() - hit.at < TTL_MS;
}
