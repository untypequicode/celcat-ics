import type { FaqItem } from "./faq.ts";
import { HOME_PAGE, REPO_URL, SITE_DESCRIPTION, SITE_NAME, type SitePage } from "./pages.ts";

export const OG_ALT = "Celcat → ICS : ton emploi du temps Celcat dans ton agenda";
const PUBLISHER = {
  "@type": "Person",
  "@id": "https://github.com/untypequicode#person",
  name: "untypequicode",
  url: "https://github.com/untypequicode",
};
const PUBLISHER_REF = { "@id": PUBLISHER["@id"] };

/** Données structurées (JSON-LD) d'une page : un seul graphe par page. */
export function jsonLd(site: string, page: SitePage, faq: FaqItem[]): string {
  const home = `${site}/`;
  const url = site + page.path;
  const nodes: Record<string, unknown>[] = [PUBLISHER];

  if (page === HOME_PAGE) {
    nodes.push(
      {
        "@type": "WebSite",
        "@id": `${home}#website`,
        url: home,
        name: SITE_NAME,
        alternateName: ["Celcat ICS", "Celcat vers Google Agenda"],
        description: SITE_DESCRIPTION,
        inLanguage: "fr-FR",
        publisher: PUBLISHER_REF,
      },
      {
        "@type": "WebApplication",
        "@id": `${home}#app`,
        name: SITE_NAME,
        url: home,
        description: SITE_DESCRIPTION,
        image: `${site}/og-image.png`,
        applicationCategory: "UtilitiesApplication",
        operatingSystem: "Web",
        browserRequirements: "Requiert JavaScript",
        inLanguage: "fr-FR",
        isAccessibleForFree: true,
        dateModified: page.lastmod,
        offers: { "@type": "Offer", price: "0", priceCurrency: "EUR" },
        featureList: [
          "Export de l'emploi du temps Celcat au format ICS",
          "Abonnement Google Agenda, Apple Calendar et Outlook",
          "Recherche de groupe, salle ou matière",
          "Mise à jour automatique et copie de secours si Celcat est en panne",
        ],
        author: PUBLISHER_REF,
        publisher: PUBLISHER_REF,
        sameAs: [REPO_URL],
      },
      {
        "@type": "SoftwareSourceCode",
        name: "celcat-ics",
        codeRepository: REPO_URL,
        programmingLanguage: ["Rust", "TypeScript"],
        author: PUBLISHER_REF,
        targetProduct: { "@id": `${home}#app` },
      },
    );
  } else {
    const crumbs = [
      { name: HOME_PAGE.label, item: home },
      { name: page.label, item: url },
    ];
    nodes.push(
      {
        "@type": "WebPage",
        "@id": `${url}#webpage`,
        url,
        name: page.title,
        description: page.description,
        inLanguage: "fr-FR",
        dateModified: page.lastmod,
        isPartOf: { "@id": `${home}#website` },
        publisher: PUBLISHER_REF,
        breadcrumb: { "@id": `${url}#breadcrumb` },
      },
      {
        "@type": "BreadcrumbList",
        "@id": `${url}#breadcrumb`,
        itemListElement: crumbs.map((c, i) => ({ "@type": "ListItem", position: i + 1, ...c })),
      },
    );
  }

  if (faq.length) {
    nodes.push({
      "@type": "FAQPage",
      "@id": `${url}#faq`,
      inLanguage: "fr-FR",
      mainEntity: faq.map((f) => ({
        "@type": "Question",
        name: f.question,
        acceptedAnswer: { "@type": "Answer", text: f.answer },
      })),
    });
  }
  // `<` échappé : le texte ne peut pas fermer la balise <script>.
  return JSON.stringify({ "@context": "https://schema.org", "@graph": nodes }).replaceAll(
    "<",
    "\\u003c",
  );
}
