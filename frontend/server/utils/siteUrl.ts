import type { H3Event } from "h3";

/** URL publique du site, sans slash final (NUXT_PUBLIC_SITE_URL ou hôte de la requête). */
export function siteUrl(event: H3Event): string {
  const configured = String(useRuntimeConfig(event).public.siteUrl || "");
  return (configured || getRequestURL(event).origin).replace(/\/$/, "");
}
