import type { APIRoute, GetStaticPaths } from "astro";

const base = import.meta.env.BASE_URL.replace(/\/?$/, "/");

// sitemap.xml needs absolute addresses, so without SITE_URL there is none.
export const getStaticPaths: GetStaticPaths = () =>
  import.meta.env.SITE ? [{ params: { file: "sitemap" } }] : [];

export const GET: APIRoute = ({ site }) =>
  new Response(`<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
  <url><loc>${new URL(base, site).href}</loc></url>
</urlset>
`);
