// https://nuxt.com/docs/api/configuration/nuxt-config
const htmlCache = {
  "cache-control":
    "public, max-age=300, s-maxage=3600, stale-while-revalidate=86400",
};

export default defineNuxtConfig({
  compatibilityDate: "2025-07-15",
  devtools: { enabled: true },
  modules: ["@nuxtjs/tailwindcss", "@nuxt/fonts"],
  // Polices auto-hébergées (téléchargées au build) avec métriques de
  // repli ajustées pour limiter le décalage de mise en page (CLS).
  fonts: {
    defaults: { weights: [400], styles: ["normal"] },
    families: [
      // Aucun poids 400 chargé auparavant : les titres s'affichaient en 500.
      { name: "Fraunces", provider: "google", weights: [500], styles: ["normal", "italic"], display: "swap" },
      { name: "Inter", provider: "google", weights: [400, 500, 700], styles: ["normal"], display: "swap" },
      { name: "Space Mono", provider: "google", weights: [400, 700], styles: ["normal"], display: "swap" },
    ],
  },
  nitro: {
    compressPublicAssets: true,
  },
  routeRules: {
    "/_nuxt/**": {
      headers: { "cache-control": "public, max-age=31536000, immutable" },
    },
    "/_fonts/**": {
      headers: { "cache-control": "public, max-age=31536000, immutable" },
    },
    "/**": {
      headers: {
        "x-content-type-options": "nosniff",
        "referrer-policy": "strict-origin-when-cross-origin",
        "x-frame-options": "SAMEORIGIN",
      },
    },
    // Pages HTML : cache court navigateur, plus long côté CDN.
    "/": { headers: htmlCache },
    "/google-agenda": { headers: htmlCache },
    "/apple-calendrier": { headers: htmlCache },
    "/outlook": { headers: htmlCache },
    "/universite-de-bordeaux": { headers: htmlCache },
  },
  css: ["~/assets/css/main.css"],
  app: {
    head: {
      htmlAttrs: { lang: "fr" },
      meta: [
        { name: "color-scheme", content: "light dark" },
        {
          name: "theme-color",
          content: "#F6F4EF",
          media: "(prefers-color-scheme: light)",
        },
        {
          name: "theme-color",
          content: "#120B08",
          media: "(prefers-color-scheme: dark)",
        },
        { name: "format-detection", content: "telephone=no" },
      ],
      link: [
        // Icônes : favicon.ico (racine, détecté automatiquement par les
        // navigateurs) + version vectorielle + icône iOS + manifest PWA.
        { rel: "icon", href: "/favicon.ico", sizes: "48x48" },
        { rel: "icon", type: "image/svg+xml", href: "/favicon.svg" },
        {
          rel: "apple-touch-icon",
          sizes: "180x180",
          href: "/apple-touch-icon.png",
        },
        { rel: "manifest", href: "/site.webmanifest" },
      ],
      script: [
        {
          // Applique le thème avant l'hydratation pour éviter le flash
          // clair/sombre (FOUC). Respecte un choix manuel stocké, sinon
          // suit la préférence système (prefers-color-scheme).
          innerHTML: `(function () {
            try {
              var stored = localStorage.getItem('color-scheme');
              var dark = stored ? stored === 'dark' : window.matchMedia('(prefers-color-scheme: dark)').matches;
              document.documentElement.classList.toggle('dark', dark);
            } catch (e) {}
          })();`,
          tagPosition: "head",
        },
        {
          src: "https://umami.untypequicode.fr/script.js",
          "data-website-id": "b96b6a81-accb-4963-bd39-0f3de56a27e2",
          defer: true,
        },
      ],
    },
  },
  runtimeConfig: {
    public: {
      // URL de base de l'API backend (celcat-to-ics). Surchargeable via
      // la variable d'environnement NUXT_PUBLIC_API_BASE_URL.
      apiBaseUrl: "http://localhost:8000",
      // URL publique du site, utilisée pour les balises canoniques et
      // Open Graph/Twitter (URLs absolues requises par ces standards).
      // Laisser vide pour une détection automatique depuis la requête
      // entrante ; surchargeable via NUXT_PUBLIC_SITE_URL en production.
      siteUrl: "",
      // Codes de vérification Google Search Console / Bing Webmaster Tools
      // (NUXT_PUBLIC_GOOGLE_SITE_VERIFICATION / NUXT_PUBLIC_BING_SITE_VERIFICATION).
      googleSiteVerification: "",
      bingSiteVerification: "",
    },
  },
});
