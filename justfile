# Cross-OS task runner recipes for bof3-modpacks.

set shell := ["sh", "-eu", "-c"]
set windows-shell := ["powershell.exe", "-NoLogo", "-Command"]

py := if os_family() == "windows" { "python" } else { "python3" }
out := "build/packs"
repeat := "build/packs-repeat"

# Show available recipes (default).
default: help

# List available recipes.
help:
    @just --justfile {{justfile()}} --list

# Check required Python 3.11+ and list optional linter tools.
doctor:
    @{{py}} -c "import shutil, sys; ok = sys.version_info >= (3, 11); print(f'  {\"ok      \" if ok else \"MISSING \"} python ({sys.version_info.major}.{sys.version_info.minor}, need >= 3.11)'); [print(f'  {\"ok      \" if shutil.which(t) else \"optional\"} {t}') for t in ('ruff', 'stylua', 'selene', 'luau-analyze', 'luau-lsp', 'just')]; sys.exit(0 if ok else 1)"

# Verify Python 3.11+ and print install hints for missing optional tools.
setup: doctor
    @{{py}} -c "import shutil; hints = {'ruff': 'pip install ruff', 'stylua': 'cargo install stylua', 'selene': 'cargo install selene', 'luau-analyze': 'install luau-analyze release binary', 'just': 'cargo install just'}; miss = [f'  hint: {k}: {v}' for k, v in hints.items() if shutil.which(k) is None]; print('\n'.join(miss) if miss else 'All optional tools are installed.')"

# Build all mod packs.
build dest=out:
    {{py}} build.py "{{dest}}" --force

# Build optional 60fps opening movie pack from a user-supplied video (never committed).
opening-60fps input tier="1080" output="build/opening-60fps.pk4":
    {{py}} opening_pack.py "{{output}}" --input "{{input}}" --tier "{{tier}}"

# Generate companion brightmaps from a user-supplied PNG directory.
brightmaps input out="build/brightmaps" *args:
    {{py}} tools/generate_brightmaps.py "{{input}}" "{{out}}" {{args}}

# Run pack, locale, and standalone unit tests.
test dest=out: (build dest)
    {{py}} tools/run_tests.py --packs-dir "{{dest}}"

# Format Python with ruff (and Luau with stylua if installed); pass --check to verify only.
format *args:
    ruff format {{args}} .
    @{{py}} -c "import shutil, subprocess, sys; from pathlib import Path; files = [str(p) for p in Path('packs').rglob('*.luau')] if Path('packs').is_dir() else []; tool = shutil.which('stylua'); args = ['--check'] if '--check' in sys.argv[1:] else []; sys.exit(subprocess.call([tool, *args, *files]) if (tool and files) else 0)" {{args}}

# Run ruff lint and Luau policy checks.
lint:
    ruff check .
    {{py}} tools/check_luau.py --allow-missing-tools

# Run Luau policy checks and fast standalone unit tests.
check-fast:
    {{py}} tools/check_luau.py --allow-missing-tools
    {{py}} tools/run_tests.py

# Verify reproducible dual-build packs and run all tests.
check dest=out repeat_dest=repeat:
    {{py}} build.py "{{dest}}" --force & p1=$!; {{py}} build.py "{{repeat_dest}}" --force & p2=$!; rc1=0; rc2=0; wait "$p1" || rc1=$?; wait "$p2" || rc2=$?; if [ "$rc1" -ne 0 ]; then exit "$rc1"; fi; if [ "$rc2" -ne 0 ]; then exit "$rc2"; fi
    @{{py}} -c "import hashlib, sys; from pathlib import Path; a, b = Path(sys.argv[1]), Path(sys.argv[2]); fa = {p.relative_to(a).as_posix(): hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted(a.rglob('*')) if p.is_file() and p.name != '.build-stamp.json'}; fb = {p.relative_to(b).as_posix(): hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted(b.rglob('*')) if p.is_file() and p.name != '.build-stamp.json'}; sys.exit(0 if fa == fb else (print(f'check: pack outputs differ: {sorted(k for k in set(fa)|set(fb) if fa.get(k) != fb.get(k))}', file=sys.stderr) or 1))" "{{dest}}" "{{repeat_dest}}"
    {{py}} tools/run_tests.py --packs-dir "{{dest}}"

# Remove generated build outputs and caches.
clean:
    @{{py}} -c "import shutil; from pathlib import Path; [shutil.rmtree(p, ignore_errors=True) for p in (Path('build'), Path('.ruff_cache'), Path('.pytest_cache'))]; [shutil.rmtree(p, ignore_errors=True) for p in Path('.').rglob('__pycache__')]"
