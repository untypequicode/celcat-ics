import type { APIRoute } from "astro";
import { ALL_PAGES, HOME_PAGE } from "../lib/pages.ts";

export const GET: APIRoute = ({ site }) => {
  const urls = ALL_PAGES.map((page) => {
    const home = page === HOME_PAGE;
    return `  <url>
    <loc>${site!.origin}${page.path}</loc>
    <lastmod>${page.lastmod}</lastmod>
    <changefreq>${home ? "weekly" : "monthly"}</changefreq>
    <priority>${home ? "1.0" : "0.7"}</priority>
  </url>`;
  }).join("\n");
  return new Response(`<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
${urls}
</urlset>
`);
};
