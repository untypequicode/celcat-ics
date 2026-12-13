import { ALL_PAGES } from "#shared/utils/pages";

export default defineEventHandler((event) => {
  const base = siteUrl(event);
  setHeader(event, "content-type", "application/xml; charset=utf-8");
  const urls = ALL_PAGES.map(
    (page) => `  <url>
    <loc>${base}${page.path}</loc>
    <lastmod>${page.lastmod}</lastmod>
    <changefreq>${page.path === "/" ? "weekly" : "monthly"}</changefreq>
    <priority>${page.path === "/" ? "1.0" : "0.7"}</priority>
  </url>`,
  ).join("\n");
  return `<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
${urls}
</urlset>
`;
});
