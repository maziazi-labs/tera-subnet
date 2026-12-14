# Local loop of Dokumentasi.md section 12.4. `make` lists the targets.
# The pipeline (.github/workflows/pipeline.yml) runs the same commands.

SHELL := /bin/bash
.DEFAULT_GOAL := help

CARGO ?= cargo
BASE ?= origin/main

# xtask checks that `verify` runs. Later commits append their check here:
# protect-tests (CM-02 and CM-08), gen-schema (CM-03), scoring-version-check (CM-09), sync-docs (CM-24).
XTASK_CHECKS ?= language-boundary gen-schema scoring-version-check

.PHONY: help
help: ## list the targets
	@grep -E '^[a-zA-Z_-]+:.*?## .*$$' $(MAKEFILE_LIST) | awk 'BEGIN {FS = ":.*?## "}; {printf "  %-14s %s\n", $$1, $$2}'

.PHONY: verify
verify: ## fmt, clippy, deny, tests, xtask checks (no Docker, no web)
	$(CARGO) fmt --all --check
	$(CARGO) clippy --workspace --all-targets -- -D warnings
	$(CARGO) deny check
	$(CARGO) nextest run --workspace
	@for check in $(XTASK_CHECKS); do $(CARGO) xtask $$check || exit 1; done
	$(CARGO) xtask protect-tests --check --lint
	@if git rev-parse --verify --quiet $(BASE) >/dev/null; then \
		$(CARGO) xtask no-manual-version --base $(BASE); \
	else \
		echo "no-manual-version: $(BASE) does not exist yet, skipped"; \
	fi
	@$(MAKE) --no-print-directory gates

.PHONY: gates
gates: ## parse every row of release-gates.toml (dry run, nothing is executed)
	@for version in $$(sed -n 's/^version = "\(.*\)"/\1/p' release-gates.toml); do \
		$(CARGO) xtask release-check --dry-run $$version || exit 1; \
	done

.PHONY: verify-full
verify-full: verify ## verify plus the Docker integration tests
	PGFINOPS_REQUIRE_DOCKER=1 $(CARGO) nextest run --workspace --features integration

.PHONY: verify-live
verify-live: ## manual check on the Bittensor testnet (needs wallets and a registered subnet)
	scripts/check_testnet.sh

.PHONY: hooks
hooks: ## install the local hooks (once per clone)
	git config core.hooksPath .githooks
	@echo "hooks installed: $$(git config core.hooksPath)"

.PHONY: unlock-tests
unlock-tests: ## let the next commit stage a protected path: make unlock-tests REASON="why"
	@test -n "$(REASON)" || { echo 'usage: make unlock-tests REASON="why"'; exit 2; }
	@printf 'Protected-Change: %s\n' "$(REASON)" > .git/protected-unlock
	@echo "unlocked for one commit; delete .git/protected-unlock afterwards"
