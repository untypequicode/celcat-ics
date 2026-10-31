import { FAQ } from '~/utils/faq'

export const SITE_NAME = 'Celcat → ICS'
export const REPO_URL = 'https://github.com/untypequicode/celcat-scraping'
// Titre < 60 caractères et description < 160 pour ne pas être tronqués dans les résultats.
const SITE_TITLE = 'Emploi du temps Celcat dans Google Agenda, Apple, Outlook'
const SITE_DESCRIPTION =
  "Synchronise ton emploi du temps Celcat (Université de Bordeaux et autres) avec Google Agenda, Apple Calendar ou Outlook. Gratuit, sans compte, mis à jour automatiquement."

/**
 * Métadonnées SEO + partage social (Open Graph, Twitter Card, JSON-LD).
 *
 * L'URL du site est déduite automatiquement de la requête entrante
 * (`useRequestURL`), sauf si `NUXT_PUBLIC_SITE_URL` est explicitement
 * configurée — pratique tant que le nom de domaine final n'est pas figé.
 */
export function useSiteSeo() {
  const config = useRuntimeConfig()
  const requestUrl = useRequestURL()

  const siteUrl = computed(() => {
    const configured = config.public.siteUrl ? String(config.public.siteUrl) : ''
    const base = configured || `${requestUrl.protocol}//${requestUrl.host}`
    return base.replace(/\/$/, '')
  })
  const pageUrl = computed(() => `${siteUrl.value}/`)
  const ogImageUrl = computed(() => `${siteUrl.value}/og-image.png`)

  useSeoMeta({
    title: SITE_TITLE,
    description: SITE_DESCRIPTION,
    author: 'untypequicode',
    applicationName: SITE_NAME,
    robots: 'index, follow, max-image-preview:large, max-snippet:-1, max-video-preview:-1',
    googleSiteVerification: (config.public.googleSiteVerification as string) || undefined,
    ogType: 'website',
    ogSiteName: SITE_NAME,
    ogTitle: SITE_TITLE,
    ogDescription: SITE_DESCRIPTION,
    ogUrl: pageUrl,
    ogImage: ogImageUrl,
    ogImageSecureUrl: ogImageUrl,
    ogImageType: 'image/png',
    ogImageWidth: 1200,
    ogImageHeight: 630,
    ogImageAlt: 'Celcat → ICS : ton emploi du temps Celcat dans ton agenda',
    ogLocale: 'fr_FR',
    twitterCard: 'summary_large_image',
    twitterTitle: SITE_TITLE,
    twitterDescription: SITE_DESCRIPTION,
    twitterImage: ogImageUrl,
    twitterImageAlt: 'Celcat → ICS : ton emploi du temps Celcat dans ton agenda'
  })

  const author = { '@type': 'Person', name: 'untypequicode', url: 'https://github.com/untypequicode' }

  const bingVerification = String(config.public.bingSiteVerification || '')

  useHead({
    meta: bingVerification ? [{ name: 'msvalidate.01', content: bingVerification }] : [],
    link: [
      { rel: 'canonical', href: pageUrl },
      { rel: 'alternate', hreflang: 'fr', href: pageUrl },
      { rel: 'alternate', hreflang: 'x-default', href: pageUrl }
    ],
    script: [
      {
        type: 'application/ld+json',
        innerHTML: computed(() =>
          JSON.stringify({
            '@context': 'https://schema.org',
            '@graph': [
              {
                '@type': 'WebSite',
                '@id': `${pageUrl.value}#website`,
                url: pageUrl.value,
                name: SITE_NAME,
                alternateName: ['Celcat ICS', 'Celcat vers Google Agenda'],
                description: SITE_DESCRIPTION,
                inLanguage: 'fr-FR'
              },
              {
                '@type': 'WebApplication',
                '@id': `${pageUrl.value}#app`,
                name: SITE_NAME,
                url: pageUrl.value,
                description: SITE_DESCRIPTION,
                image: ogImageUrl.value,
                applicationCategory: 'UtilitiesApplication',
                operatingSystem: 'Web',
                browserRequirements: 'Requiert JavaScript',
                inLanguage: 'fr-FR',
                isAccessibleForFree: true,
                offers: { '@type': 'Offer', price: '0', priceCurrency: 'EUR' },
                featureList: [
                  'Export de l\'emploi du temps Celcat au format ICS',
                  'Abonnement Google Agenda, Apple Calendar et Outlook',
                  'Recherche de groupe, salle ou matière',
                  'Mise à jour automatique et copie de secours si Celcat est en panne'
                ],
                author,
                sameAs: [REPO_URL]
              },
              {
                '@type': 'SoftwareSourceCode',
                name: 'celcat-scraping',
                codeRepository: REPO_URL,
                programmingLanguage: ['Rust', 'TypeScript', 'Vue'],
                author,
                targetProduct: { '@id': `${pageUrl.value}#app` }
              },
              {
                '@type': 'FAQPage',
                mainEntity: FAQ.map((item) => ({
                  '@type': 'Question',
                  name: item.question,
                  acceptedAnswer: { '@type': 'Answer', text: item.answer }
                }))
              }
            ]
          })
        )
      }
    ]
  })

  return { siteUrl, ogImageUrl }
}
