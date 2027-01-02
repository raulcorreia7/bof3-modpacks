# bof3-modpacks front door: cross-OS wrappers over pack build, lint, and test scripts.

.DELETE_ON_ERROR:
.DEFAULT_GOAL := help

OUT ?= build/packs
BRIGHTMAPS_OUT := $(if $(filter command line environment,$(origin OUT)),$(OUT),build/brightmaps)
REPEAT ?= build/packs-repeat
TIER ?= 1080
OPENING_OUT ?= build/opening-60fps.zip
PYTHON := $(shell if command -v python3 >/dev/null 2>&1; then echo python3; elif command -v python >/dev/null 2>&1; then echo python; else echo python3; fi)

.PHONY: help doctor setup build opening-60fps brightmaps test format format-check lint check-fast check clean distclean

help: ## List the targets (default).
	@echo "bof3-modpacks: pack sources, localization, and verification scripts"
	@awk -F':.*## ' '/^[a-z0-9-]+:.*## /{printf "  %-14s %s\n", $$1, $$2}' $(MAKEFILE_LIST)
	@echo "Variables: OUT=$(OUT) (pack output dir), CHECK=1 (format: verify only)."

doctor: ## Check required Python 3.11+ and list optional linter tools.
	@$(PYTHON) -c "import shutil, sys; ok = sys.version_info >= (3, 11); print(f'  {\"ok      \" if ok else \"MISSING \"} python ({sys.version_info.major}.{sys.version_info.minor}, need >= 3.11)'); [print(f'  {\"ok      \" if shutil.which(t) else \"optional\"} {t}') for t in ('ruff', 'stylua', 'selene', 'luau-analyze', 'luau-lsp')]; sys.exit(0 if ok else 1)"

setup: ## Verify Python 3.11+ and print install hints for missing optional tools.
	@$(MAKE) doctor
	@$(PYTHON) -c "import shutil; hints = {'ruff': 'pip install ruff', 'stylua': 'cargo install stylua', 'selene': 'cargo install selene', 'luau-analyze': 'install luau-analyze release binary'}; miss = [f'  hint: {k}: {v}' for k, v in hints.items() if shutil.which(k) is None]; print('\n'.join(miss) if miss else 'All optional tools are installed.')"

build: ## Build all mod packs into OUT.
	$(PYTHON) build.py "$(OUT)" --force

opening-60fps: ## Build optional 60fps opening movie pack: make opening-60fps INPUT=<video>.
	@if [ -z "$(INPUT)" ]; then echo "usage: make opening-60fps INPUT=<video> [TIER=1080] [OPENING_OUT=build/opening-60fps.zip]" >&2; exit 2; fi
	$(PYTHON) opening_pack.py "$(OPENING_OUT)" --input "$(INPUT)" --tier "$(TIER)"

brightmaps: ## Generate companion brightmaps: make brightmaps INPUT=<png-dir> [OUT=build/brightmaps].
	@if [ -z "$(INPUT)" ]; then echo "usage: make brightmaps INPUT=<png-dir> [OUT=build/brightmaps] [GAIN=1.0] [SUFFIX=_e] [PREVIEW=1]" >&2; exit 2; fi
	$(PYTHON) tools/generate_brightmaps.py "$(INPUT)" "$(BRIGHTMAPS_OUT)" $(if $(GAIN),--gain "$(GAIN)") $(if $(SUFFIX),--suffix "$(SUFFIX)") $(if $(filter 1,$(PREVIEW)),--preview)

test: build ## Build packs and run pack, locale, and standalone unit tests.
	$(PYTHON) tests/test_packs.py "$(OUT)"
	$(PYTHON) -m unittest discover -s tests

format: ## Format Python with ruff (and Luau with stylua if installed); CHECK=1 verifies only.
	ruff format $(if $(filter 1,$(CHECK)),--check) .
	@$(PYTHON) -c "import shutil, subprocess, sys; from pathlib import Path; files = [str(p) for p in Path('packs').rglob('*.luau')] if Path('packs').is_dir() else []; tool = shutil.which('stylua'); args = ['--check'] if '$(CHECK)' == '1' else []; sys.exit(subprocess.call([tool, *args, *files]) if (tool and files) else 0)"

format-check: ## Verify Python and Luau formatting.
	$(MAKE) format CHECK=1

lint: ## Run ruff lint and Luau policy checks.
	ruff check .
	$(PYTHON) tools/check_luau.py --allow-missing-tools

check-fast: ## Run Luau policy checks and fast standalone unit tests.
	$(PYTHON) tools/check_luau.py --allow-missing-tools
	$(PYTHON) -m unittest discover -s tests

check: ## Verify reproducible dual-build packs and run all tests.
	@$(PYTHON) build.py "$(OUT)" --force & p1=$$!; $(PYTHON) build.py "$(REPEAT)" --force & p2=$$!; rc1=0; rc2=0; wait "$$p1" || rc1=$$?; wait "$$p2" || rc2=$$?; if [ "$$rc1" -ne 0 ]; then exit "$$rc1"; fi; if [ "$$rc2" -ne 0 ]; then exit "$$rc2"; fi
	@$(PYTHON) -c "import hashlib, sys; from pathlib import Path; a, b = Path(sys.argv[1]), Path(sys.argv[2]); fa = {p.relative_to(a).as_posix(): hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted(a.rglob('*')) if p.is_file() and p.name != '.build-stamp.json'}; fb = {p.relative_to(b).as_posix(): hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted(b.rglob('*')) if p.is_file() and p.name != '.build-stamp.json'}; sys.exit(0 if fa == fb else (print(f'check: pack outputs differ: {sorted(k for k in set(fa)|set(fb) if fa.get(k) != fb.get(k))}', file=sys.stderr) or 1))" "$(OUT)" "$(REPEAT)"
	$(PYTHON) tests/test_packs.py "$(OUT)"
	$(PYTHON) -m unittest discover -s tests

clean: ## Remove generated build outputs and caches.
	@$(PYTHON) -c "import shutil; from pathlib import Path; [shutil.rmtree(p, ignore_errors=True) for p in (Path('build'), Path('.ruff_cache'), Path('.pytest_cache'))]; [shutil.rmtree(p, ignore_errors=True) for p in Path('.').rglob('__pycache__')]"

distclean: clean ## Remove all generated outputs and caches.
