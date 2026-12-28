# Une seule image : le site construit par Astro et le serveur Rust qui le sert.

FROM node:24-alpine AS site
WORKDIR /site
RUN corepack enable
COPY frontend/package.json frontend/pnpm-lock.yaml frontend/pnpm-workspace.yaml ./
RUN pnpm install --frozen-lockfile
COPY frontend/ ./
RUN ASTRO_TELEMETRY_DISABLED=1 pnpm run build

FROM rust:1-alpine AS server
RUN apk add --no-cache musl-dev
WORKDIR /app
# Dépendances d'abord : elles ne sont recompilées que si Cargo.lock change.
COPY backend/Cargo.toml backend/Cargo.lock ./
RUN mkdir src && echo 'fn main() {}' > src/main.rs && cargo build --release --locked && rm -r src
COPY backend/src ./src
RUN touch src/main.rs && cargo build --release --locked && mkdir /cache

# Rien d'autre que le programme et le site : ni shell, ni gestionnaire de paquets.
FROM scratch
COPY --from=server /app/target/release/celcat-ics /celcat-ics
COPY --from=site /site/dist /site
# 1000 : propriétaire du volume de cache créé par les images de la version 1.
COPY --from=server --chown=1000:1000 /cache /app/cache
ENV CACHE_DIR=/app/cache SITE_DIR=/site
USER 1000:1000
EXPOSE 8000
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s CMD ["/celcat-ics", "healthcheck"]
ENTRYPOINT ["/celcat-ics"]
