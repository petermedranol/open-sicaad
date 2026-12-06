# Frontend Open SICAAD (Angular). Versión de Node fija (LTS).
ARG NODE_VERSION=24.23.0

# dev: `ng build --watch` (compose, servicio web). El código se monta en /app.
FROM node:${NODE_VERSION}-bookworm-slim AS dev
ENV NG_CLI_ANALYTICS=false \
    npm_config_update_notifier=false
WORKDIR /app
USER node
CMD ["sh", "-c", "[ -x node_modules/.bin/ng ] || npm ci; exec npx ng build --watch --configuration development"]

# build: compilación de producción (build por defecto: API real, sin mock).
FROM node:${NODE_VERSION}-bookworm-slim AS build
ENV NG_CLI_ANALYTICS=false
WORKDIR /app
COPY apps/web/package.json apps/web/package-lock.json ./
RUN npm ci
COPY apps/web/ ./
RUN npx ng build --configuration production

# prod: estáticos dentro de la imagen de Caddy (mismo origen que la API detrás del proxy).
FROM caddy:2.11.9-alpine AS prod
COPY --from=build /app/dist/web/browser /srv/web
COPY infra/web/Caddyfile.prod /etc/caddy/Caddyfile
