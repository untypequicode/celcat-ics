import { SITE_NAME, SITE_DESCRIPTION } from '#shared/utils/pages'

export { SITE_NAME }
export const REPO_URL = 'https://github.com/untypequicode/celcat-scraping'

const OG_ALT = 'Celcat → ICS : ton emploi du temps Celcat dans ton agenda'
const PUBLISHER_ID = 'https://github.com/untypequicode#person'

export interface SeoBreadcrumb {
  name: string
  path: string
}

export interface SiteSeoOptions {
  /** Chemin de la page, ex. « / » ou « /outlook ». */
  path: string
  title: string
  description: string
  /** Date de dernière modification (AAAA-MM-JJ). */
  dateModified?: string
  /** Fil d'Ariane (accueil inclus) → BreadcrumbList. */
  breadcrumbs?: SeoBreadcrumb[]
  /** Questions/réponses → FAQPage. */
  faq?: { question: string; answer: string }[]
  /** Page d'accueil : ajoute WebSite + WebApplication (+ code source). */
  home?: boolean
  /** Page à ne pas indexer (erreurs). */
  noindex?: boolean
}

/**
 * Métadonnées SEO + partage social (Open Graph, Twitter Card, JSON-LD)
 * pour une page donnée.
 *
 * L'URL du site est déduite automatiquement de la requête entrante
 * (`useRequestURL`), sauf si `NUXT_PUBLIC_SITE_URL` est explicitement
 * configurée. Un seul script JSON-LD (@graph) est émis par page.
 */
export function useSiteSeo(options: SiteSeoOptions) {
  const config = useRuntimeConfig()
  const requestUrl = useRequestURL()

  const siteUrl = computed(() => {
    const configured = config.public.siteUrl ? String(config.public.siteUrl) : ''
    const base = configured || `${requestUrl.protocol}//${requestUrl.host}`
    return base.replace(/\/$/, '')
  })
  const abs = (path: string) => `${siteUrl.value}${path}`
  const pageUrl = computed(() => abs(options.path))
  const ogImageUrl = computed(() => abs('/og-image.png'))
  const { title, description } = options

  useSeoMeta({
    title,
    description,
    author: 'untypequicode',
    applicationName: SITE_NAME,
    robots: options.noindex
      ? 'noindex, nofollow'
      : 'index, follow, max-image-preview:large, max-snippet:-1, max-video-preview:-1',
    googleSiteVerification: (config.public.googleSiteVerification as string) || undefined,
    ogType: 'website',
    ogSiteName: SITE_NAME,
    ogTitle: title,
    ogDescription: description,
    ogUrl: pageUrl,
    ogImage: ogImageUrl,
    ogImageSecureUrl: ogImageUrl,
    ogImageType: 'image/png',
    ogImageWidth: 1200,
    ogImageHeight: 630,
    ogImageAlt: OG_ALT,
    ogLocale: 'fr_FR',
    twitterCard: 'summary_large_image',
    twitterTitle: title,
    twitterDescription: description,
    twitterImage: ogImageUrl,
    twitterImageAlt: OG_ALT
  })

  const bingVerification = String(config.public.bingSiteVerification || '')

  const publisher = {
    '@type': 'Person',
    '@id': PUBLISHER_ID,
    name: 'untypequicode',
    url: 'https://github.com/untypequicode'
  }

  const graph = computed(() => {
    const homeUrl = abs('/')
    const nodes: Record<string, unknown>[] = [publisher]

    if (options.home) {
      nodes.push(
        {
          '@type': 'WebSite',
          '@id': `${homeUrl}#website`,
          url: homeUrl,
          name: SITE_NAME,
          alternateName: ['Celcat ICS', 'Celcat vers Google Agenda'],
          description: SITE_DESCRIPTION,
          inLanguage: 'fr-FR',
          publisher: { '@id': PUBLISHER_ID }
        },
        {
          '@type': 'WebApplication',
          '@id': `${homeUrl}#app`,
          name: SITE_NAME,
          url: homeUrl,
          description: SITE_DESCRIPTION,
          image: ogImageUrl.value,
          applicationCategory: 'UtilitiesApplication',
          operatingSystem: 'Web',
          browserRequirements: 'Requiert JavaScript',
          inLanguage: 'fr-FR',
          isAccessibleForFree: true,
          dateModified: options.dateModified,
          offers: { '@type': 'Offer', price: '0', priceCurrency: 'EUR' },
          featureList: [
            "Export de l'emploi du temps Celcat au format ICS",
            'Abonnement Google Agenda, Apple Calendar et Outlook',
            'Recherche de groupe, salle ou matière',
            'Mise à jour automatique et copie de secours si Celcat est en panne'
          ],
          author: { '@id': PUBLISHER_ID },
          publisher: { '@id': PUBLISHER_ID },
          sameAs: [REPO_URL]
        },
        {
          '@type': 'SoftwareSourceCode',
          name: 'celcat-scraping',
          codeRepository: REPO_URL,
          programmingLanguage: ['Rust', 'TypeScript', 'Vue'],
          author: { '@id': PUBLISHER_ID },
          targetProduct: { '@id': `${homeUrl}#app` }
        }
      )
    } else if (!options.noindex) {
      nodes.push({
        '@type': 'WebPage',
        '@id': `${pageUrl.value}#webpage`,
        url: pageUrl.value,
        name: title,
        description,
        inLanguage: 'fr-FR',
        dateModified: options.dateModified,
        isPartOf: { '@id': `${homeUrl}#website` },
        publisher: { '@id': PUBLISHER_ID },
        ...(options.breadcrumbs ? { breadcrumb: { '@id': `${pageUrl.value}#breadcrumb` } } : {})
      })
    }

    if (options.breadcrumbs?.length) {
      nodes.push({
        '@type': 'BreadcrumbList',
        '@id': `${pageUrl.value}#breadcrumb`,
        itemListElement: options.breadcrumbs.map((crumb, index) => ({
          '@type': 'ListItem',
          position: index + 1,
          name: crumb.name,
          item: abs(crumb.path)
        }))
      })
    }

    if (options.faq?.length) {
      nodes.push({
        '@type': 'FAQPage',
        '@id': `${pageUrl.value}#faq`,
        inLanguage: 'fr-FR',
        mainEntity: options.faq.map((item) => ({
          '@type': 'Question',
          name: item.question,
          acceptedAnswer: { '@type': 'Answer', text: item.answer }
        }))
      })
    }

    return { '@context': 'https://schema.org', '@graph': nodes }
  })

  useHead({
    meta: bingVerification ? [{ name: 'msvalidate.01', content: bingVerification }] : [],
    link: options.noindex
      ? []
      : [
          { rel: 'canonical', href: pageUrl },
          { rel: 'alternate', hreflang: 'fr', href: pageUrl },
          { rel: 'alternate', hreflang: 'x-default', href: pageUrl }
        ],
    script: options.noindex
      ? []
      : [
          {
            type: 'application/ld+json',
            innerHTML: computed(() => JSON.stringify(graph.value))
          }
        ]
  })

  return { siteUrl, ogImageUrl }
}

