# FastyRusty starter. `make verify` is the one command to run before you finish.
PRESET ?= corporate
PORT   ?= 8000
CARGO  ?= cargo
JOBS   ?=
SMOKE_PORT ?= 18700
J      := $(if $(JOBS),-j $(JOBS),)

.PHONY: help dev run build release test lint fmt fmt-check clippy verify smoke smoke-all export clean-data

help: ## Show targets
	@awk -F':.*## ' '/^[a-z-]+:.*## / { printf "  %-12s %s\n", $$1, $$2 }' $(MAKEFILE_LIST)

dev: ## Dev server on 127.0.0.1:$(PORT) for $(PRESET) (/healthz answers when ready)
	$(CARGO) run $(J) --locked -- dev --preset $(PRESET) --port $(PORT)

build: ## Debug build of the `site` binary
	$(CARGO) build $(J) --locked

release: ## Release build: target/release/site (single binary, assets embedded)
	$(CARGO) build $(J) --locked --release

test: ## Unit + feature tests (all presets)
	$(CARGO) test $(J) --locked --workspace

fmt: ## Format the code
	$(CARGO) fmt --all

fmt-check:
	$(CARGO) fmt --all -- --check

clippy:
	$(CARGO) clippy $(J) --locked --workspace --all-targets -- -D warnings

lint: fmt-check clippy ## fmt --check + clippy -D warnings

verify: fmt-check clippy test build ## fmt + clippy + test + build: must pass before you finish
	@echo "verify: OK"

smoke: build ## curl end-to-end check of one preset: make smoke PRESET=shop
	scripts/smoke.sh $(PRESET) $(SMOKE_PORT)

smoke-all: build ## curl end-to-end check of every preset
	@for p in crm kanban blog corporate shop; do scripts/smoke.sh $$p || exit 1; done

export: ## Single-preset copy for BuildY: make export PRESET=blog OUT=/tmp/blog-site
	scripts/export-preset.sh $(PRESET) $(OUT)

clean-data: ## Delete the local SQLite database, uploads and app key in storage/app
	rm -rf storage/app/database.sqlite* storage/app/media storage/app/app.key
