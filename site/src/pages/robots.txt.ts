import type { APIRoute } from "astro";

const base = import.meta.env.BASE_URL.replace(/\/?$/, "/");

export const GET: APIRoute = ({ site }) =>
  new Response(`User-agent: *\nAllow: /\n${site ? `\nSitemap: ${new URL(`${base}sitemap.xml`, site).href}\n` : ""}`);
