# Laboratorio Open SICAAD. Todo corre en Docker; no hace falta PHP/Rust/Postgres en el host.
DC = docker compose
# minio-init y migrate son tareas de un solo uso (terminan con exit 0): no entran en --wait
LONG_RUNNING = caddy api worker scheduler core postgres valkey mailpit minio
PORT ?= $(shell grep -E '^CADDY_PORT=' .env 2>/dev/null | cut -d= -f2 || echo 8100)

.PHONY: init up down logs ps shell-api shell-core artisan migrate api-rebuild test test-api test-core smoke reset build-prod

# Crea .env desde .env.example con contraseñas aleatorias, y genera APP_KEY y UID/GID si faltan.
init:
	@if [ ! -f .env ]; then \
	  cp .env.example .env; \
	  for k in POSTGRES_PASSWORD APP_DB_PASSWORD VALKEY_PASSWORD MINIO_ROOT_PASSWORD MINIO_APP_PASSWORD; do \
	    sed -i "s|^$$k=.*|$$k=$$(openssl rand -hex 24)|" .env; \
	  done; \
	fi
	@grep -q '^APP_KEY=base64:' .env || sed -i "s|^APP_KEY=.*|APP_KEY=base64:$$(openssl rand -base64 32)|" .env
	@sed -i "s|^APP_UID=.*|APP_UID=$$(id -u)|; s|^APP_GID=.*|APP_GID=$$(id -g)|" .env

up: init
	$(DC) up -d --build
	$(DC) up -d --wait $(LONG_RUNNING)
	@echo "Laboratorio listo en http://localhost:$(PORT)"

down:
	$(DC) down

logs:
	$(DC) logs -f --tail=100

ps:
	$(DC) ps

shell-api:
	$(DC) exec api bash

shell-core:
	$(DC) exec core bash

# Comandos de la app (Laravel Rust). Uso: make artisan ARGS="route:list"
artisan:
	$(DC) exec -T api cargo run -q -- $(ARGS)

migrate:
	$(DC) exec -T api cargo run -q -- migrate --force

# Tras cambiar el código de la API: recompila UNA vez, migra y recrea api, worker y scheduler juntos
# (comparten binario; si solo se recrea uno, los otros siguen con el binario viejo).
api-rebuild:
	$(DC) stop worker scheduler api
	$(DC) run --rm --no-deps -T api cargo build
	$(DC) run --rm --no-deps -T api cargo run -q -- migrate --force
	$(DC) up -d --force-recreate --no-deps --wait api
	$(DC) up -d --force-recreate --no-deps worker scheduler

test: test-api test-core

test-api:
	$(DC) exec -T api sh -c 'DATABASE_URL="$$TEST_DATABASE_URL" cargo test'

test-core:
	$(DC) exec -T core cargo test
	$(DC) exec -T core cargo clippy --all-targets -- -D warnings
	$(DC) exec -T core cargo fmt --check

smoke:
	@PORT=$(PORT) DC="$(DC)" ./scripts/smoke.sh

# Construye las imágenes de producción (en CI se publicarán como ghcr.io/<owner>/open-sicaad-api|core).
build-prod:
	docker build -f infra/api/Dockerfile --target prod -t open-sicaad/api:prod .
	docker build -f infra/rust/Dockerfile --target prod -t open-sicaad/core:prod .

# Frontend Angular (apps/web). Todo en Docker (node fijo); los targets web-* corren en un contenedor efímero.
WEB_RUN = docker run --rm -u $$(id -u):$$(id -g) -e HOME=/tmp -e NG_CLI_ANALYTICS=false -v $(CURDIR)/apps/web:/app -w /app node:24.23.0-bookworm-slim
PLAYWRIGHT_IMAGE = mcr.microsoft.com/playwright:v1.65.2-noble

.PHONY: web-install web-build web-test web-lint web-shell web-build-prod e2e e2e-real

web-install:
	$(WEB_RUN) npm ci

web-build:
	$(WEB_RUN) sh -c '[ -x node_modules/.bin/ng ] || npm ci; npx ng build'

web-test:
	$(WEB_RUN) sh -c '[ -x node_modules/.bin/ng ] || npm ci; npx ng test --watch=false'

web-lint:
	$(WEB_RUN) sh -c '[ -x node_modules/.bin/ng ] || npm ci; npx ng lint'

web-shell:
	docker run --rm -it -u $$(id -u):$$(id -g) -e HOME=/tmp -v $(CURDIR)/apps/web:/app -w /app node:24.23.0-bookworm-slim bash

web-build-prod:
	docker build -f infra/web/Dockerfile --target prod -t open-sicaad/web:prod .

# Playwright. Por defecto contra el build con mock del contrato (E2E_MODE=mock);
# con E2E_MODE=real prueba el stack levantado en http://host.docker.internal:$(PORT) (API real, sin mock).
E2E_MODE ?= mock
e2e:
	$(WEB_RUN) sh -c '[ -x node_modules/.bin/ng ] || npm ci; [ "$(E2E_MODE)" != mock ] || npx ng build --configuration mock --output-path dist/mock'
	docker run --rm --ipc=host -u $$(id -u):$$(id -g) -e HOME=/tmp -e E2E_MODE=$(E2E_MODE) -e E2E_BASE_URL=$(E2E_BASE_URL) \
	  --add-host=host.docker.internal:host-gateway -v $(CURDIR)/apps/web:/app -w /app $(PLAYWRIGHT_IMAGE) npx playwright test

# e2e contra la API real: crea antes los fixtures (ana@, twofa@, super@example.org y el token `valid-token`).
e2e-real:
	$(DC) exec -T api cargo run -q -- open-sicaad:seed-e2e
	$(DC) exec -T postgres sh -c 'psql -q -U "$$POSTGRES_USER" -d "$$POSTGRES_DB" -v ON_ERROR_STOP=1' < scripts/seed-e2e-extra.sql
	$(MAKE) e2e E2E_MODE=real E2E_BASE_URL=http://host.docker.internal:$(PORT)

# Borra contenedores, red y volúmenes (datos incluidos).
reset:
	$(DC) down -v --remove-orphans
