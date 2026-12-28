import preact from "@astrojs/preact";
import { defineConfig, fontProviders } from "astro/config";

const font = (name, cssVariable, weights, styles, fallbacks) => ({
  provider: fontProviders.google(),
  name,
  cssVariable,
  weights,
  styles,
  subsets: ["latin", "latin-ext"],
  fallbacks,
});

// Site entièrement statique : le serveur Rust (backend/) sert les fichiers de dist/.
export default defineConfig({
  // Adresse remplacée au démarrage du serveur par SITE_URL (voir backend/src/site.rs).
  site: "https://site.invalid",
  output: "static",
  trailingSlash: "never",
  // Le mode par défaut (« jsx ») colle un mot au lien écrit sur la ligne suivante.
  compressHTML: true,
  build: { format: "file", inlineStylesheets: "never" },
  integrations: [preact()],
  // Polices téléchargées à la construction, avec des métriques de repli ajustées (CLS).
  fonts: [
    font("Fraunces", "--font-serif", [500], ["normal", "italic"], ["Georgia", "serif"]),
    font("Inter", "--font-sans", [400, 500, 700], ["normal"], ["system-ui", "sans-serif"]),
    font("Space Mono", "--font-mono", [400, 700], ["normal"], ["ui-monospace", "monospace"]),
  ],
  devToolbar: { enabled: false },
  vite: {
    // En développement, l'API est le serveur Rust lancé à côté (`cargo run`).
    server: {
      proxy: Object.fromEntries(
        ["/calendar.ics", "/resources"].map((p) => [p, "http://localhost:8000"]),
      ),
    },
  },
});
