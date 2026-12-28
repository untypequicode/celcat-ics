import type { APIRoute } from "astro";
import { ALL_PAGES, REPO_URL, SITE_DESCRIPTION, SITE_NAME } from "../lib/pages.ts";

export const GET: APIRoute = ({ site }) => {
  const pages = ALL_PAGES.map(
    (page) => `- [${page.label}](${site!.origin}${page.path}) : ${page.description}`,
  ).join("\n");
  return new Response(`# ${SITE_NAME}

> ${SITE_DESCRIPTION}

Outil étudiant gratuit, open source et non officiel : il n'est ni affilié ni validé par une université ou par l'éditeur de Celcat. Il convertit un emploi du temps Celcat Calendar public en lien d'abonnement ICS, utilisable dans Google Agenda, Apple Calendrier, Outlook et toute application compatible iCal. Aucun compte ni identifiant universitaire n'est nécessaire.

## Pages

${pages}

## Liens

- [Code source](${REPO_URL})
`);
};
