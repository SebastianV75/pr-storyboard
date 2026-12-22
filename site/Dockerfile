FROM node:22.24.0-alpine AS build
WORKDIR /app
COPY package.json package-lock.json ./
RUN npm ci
COPY . .
# Read when building: canonical, og:url, og:image, robots.txt and the sitemap.
ARG SITE_URL=https://twoup.sebasval.dev
RUN SITE_URL="$SITE_URL" npm run build

FROM caddy:2.11.9-alpine
COPY Caddyfile /etc/caddy/Caddyfile
COPY --from=build /app/dist /srv
EXPOSE 80
HEALTHCHECK --interval=10s --timeout=3s --start-period=3s CMD wget -q -O /dev/null http://127.0.0.1/ || exit 1
