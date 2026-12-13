import { ALL_PAGES, SITE_DESCRIPTION, SITE_NAME } from "#shared/utils/pages";

export default defineEventHandler((event) => {
  const base = siteUrl(event);
  setHeader(event, "content-type", "text/plain; charset=utf-8");
  const pages = ALL_PAGES.map(
    (page) => `- [${page.label}](${base}${page.path}) : ${page.description}`,
  ).join("\n");
  return `# ${SITE_NAME}

> ${SITE_DESCRIPTION}

Outil étudiant gratuit, open source et non officiel : il n'est ni affilié ni validé par une université ou par l'éditeur de Celcat. Il convertit un emploi du temps Celcat Calendar public en lien d'abonnement ICS, utilisable dans Google Agenda, Apple Calendrier, Outlook et toute application compatible iCal. Aucun compte ni identifiant universitaire n'est nécessaire.

## Pages

${pages}

## Liens

- [Code source](https://github.com/untypequicode/celcat-scraping)
`;
});
