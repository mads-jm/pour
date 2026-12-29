#!/usr/bin/env bash
# qa-env.sh: a ready-to-go QA environment for a release walkthrough.
#
#   scripts/qa-env.sh <absolute path to a scratch Obsidian vault>
#
# What it does:
#   1. Checks the vault looks like a scratch vault: absolute, has .obsidian/,
#      and holds at most 50 notes outside what this script seeds.
#   2. Moves everything already in it, except .obsidian/ and _previous/, into
#      <vault>/_previous/<timestamp>/. Nothing is deleted.
#   3. Seeds notes dated relative to today: beans on the shelf and archived,
#      one note per shelf flag, brewers, old captures with quoted numbers, a
#      journal note and a habit note for update mode.
#   4. Makes a fresh POUR_HOME (mktemp -d) holding config.toml, the extra
#      configs the walkthrough loads, secrets.toml when the vault's Local REST
#      API plugin is set up, and env.sh, which you source.
#
# Never point it at a vault you use. Pour never expands `~`, so the path must
# be absolute.

set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
assets="$here/qa"

die() { printf 'qa-env: %s\n' "$*" >&2; exit 1; }
warn() { printf 'qa-env: warning: %s\n' "$*" >&2; }

[[ $# -eq 1 ]] || die "usage: scripts/qa-env.sh <absolute path to a scratch vault>"
vault="${1%/}"

# ── 1. Is this a scratch vault? ──────────────────────────────────────────────
[[ "$vault" == /* ]] || die "'$vault' isn't absolute (Pour doesn't expand ~)"
[[ "$vault" != *"'"* ]] || die "the vault path can't hold a ' (it goes in a TOML literal string)"
command -v python3 >/dev/null || die "needs python3"
[[ -d "$vault" ]] || die "'$vault' doesn't exist"
[[ -d "$vault/.obsidian" ]] || die "'$vault' has no .obsidian/, so it isn't an Obsidian vault"

notes=$(find "$vault" \( -path "$vault/.obsidian" -o -path "$vault/_previous" \) -prune \
    -o -type f -name '*.md' -print | wc -l)
(( notes <= 50 )) || die "'$vault' holds $notes notes; that's not a scratch vault. Use an empty one."

# ── 2. Move what's there aside ───────────────────────────────────────────────
stamp=$(date +%Y%m%d-%H%M%S)
shopt -s dotglob nullglob
existing=()
for entry in "$vault"/*; do
    case "$(basename "$entry")" in
        .obsidian | _previous) ;;
        *) existing+=("$entry") ;;
    esac
done
if (( ${#existing[@]} > 0 )); then
    mkdir -p "$vault/_previous/$stamp"
    mv -- "${existing[@]}" "$vault/_previous/$stamp/"
    printf 'Moved %d item(s) already in the vault to _previous/%s/\n' "${#existing[@]}" "$stamp"
fi
shopt -u dotglob nullglob

# ── 3. Seed notes ────────────────────────────────────────────────────────────
# A date N days before today (GNU date, then BSD date).
ago() {
    date -d "-$1 days" +%Y-%m-%d 2>/dev/null || date -v "-$1d" +%Y-%m-%d
}
today=$(ago 0)

write() { # write <vault-relative path>, content on stdin
    mkdir -p "$(dirname "$vault/$1")"
    cat >"$vault/$1"
}

# bean <path> <frontmatter lines> [<log rows>]
# The log is what autocreate writes for [templates.bean.archive]: `## Log`,
# a header row of added, the restock fields and removed, then the rows.
bean() {
    {
        printf -- '---\n%s---\n' "$2"
        if [[ $# -ge 3 ]]; then
            printf '\n## Log\n\n| added | roast_date | bag_weight_g | price | removed |\n| --- | --- | --- | --- | --- |\n%s' "$3"
        fi
    } | write "$1"
}
shelf="Coffee/Beans"
archive="Coffee/Beans/archive"

# On the shelf, no flag. Shelf order sorts by roast_date, then last_added,
# then date; a hint from a later key carries `~`.
bean "$shelf/Kiambu Peaberry.md" "date: $(ago 10)
name: Kiambu Peaberry
roaster: Sample Roasters
roast_date: $(ago 12)
bag_weight_g: 250
price: 21
status: shelf
stocked: 1
last_added: $(ago 10)
" "| $(ago 10) | $(ago 12) | 250 | 21 |  |
"
bean "$shelf/Huila Pink Bourbon.md" "date: $(ago 120)
name: Huila Pink Bourbon
roaster: Sample Roasters
roast_date: $(ago 60)
bag_weight_g: 340
price: 26
status: shelf
stocked: 2
last_added: $(ago 55)
last_removed: $(ago 56)
" "| $(ago 120) | $(ago 125) | 340 | 24 | $(ago 56) |
| $(ago 55) | $(ago 60) | 340 | 26 |  |
"
bean "$shelf/Sidamo Natural.md" "date: $(ago 28)
name: Sidamo Natural
roast_date: $(ago 30)  # a trailing comment, still a date
bag_weight_g: 250
status: shelf
stocked: 1
last_added: $(ago 28)
" "| $(ago 28) | $(ago 30) | 250 |  |  |
"
bean "$shelf/Night Market Blend.md" "date: $(ago 40)
name: Night Market Blend
bag_weight_g: 500
price: 30
status: shelf
stocked: 1
last_added: $(ago 40)
" "| $(ago 40) |  | 500 | 30 |  |
"
# Legacy notes from before the archive: no status, no log, so no flag.
bean "$shelf/House Espresso.md" "date: $(ago 154)
name: House Espresso
roaster: Sample Roasters
"
bean "$shelf/Mystery Bag.md" "roast_date: 03/05/26
"

# Archived, no flag.
bean "$archive/Gesha Village.md" "date: $(ago 200)
name: Gesha Village
roast_date: $(ago 205)
bag_weight_g: 100
price: 45
status: archived
stocked: 1
last_added: $(ago 200)
last_removed: $(ago 170)
" "| $(ago 200) | $(ago 205) | 100 | 45 | $(ago 170) |
"
bean "$archive/Santos Yellow.md" "date: $(ago 300)
name: Santos Yellow
roast_date: $(ago 250)
bag_weight_g: 1000
price: 38
status: archived
stocked: 2
last_added: $(ago 250)
last_removed: $(ago 190)
" "| $(ago 300) | $(ago 305) | 1000 | 36 | $(ago 255) |
| $(ago 250) | $(ago 250) | 1000 | 38 | $(ago 190) |
"

# One flag each (src/tui/shelf_screen/flags.rs).
# On the shelf, marked archived, last row closed: an archive whose move
# failed. Fix: f move into archive/.
bean "$shelf/Ridge Line.md" "date: $(ago 90)
name: Ridge Line
roast_date: $(ago 92)
status: archived
stocked: 1
last_added: $(ago 90)
last_removed: $(ago 20)
" "| $(ago 90) | $(ago 92) | 250 | 20 | $(ago 20) |
"
# Archived with its last row open. Fix: f close the last row.
bean "$archive/Fern Hollow.md" "date: $(ago 80)
name: Fern Hollow
roast_date: $(ago 82)
status: archived
stocked: 1
last_added: $(ago 80)
" "| $(ago 80) | $(ago 82) | 250 | 19 |  |
"
# Archived, closed, but status still says shelf. Fix: f set status to archived.
bean "$archive/Oak Terrace.md" "date: $(ago 150)
name: Oak Terrace
roast_date: $(ago 152)
status: shelf
stocked: 1
last_added: $(ago 150)
last_removed: $(ago 110)
" "| $(ago 150) | $(ago 152) | 250 | 22 | $(ago 110) |
"
# On the shelf with no open bag. Fix: r restocks.
bean "$shelf/Iris Valley.md" "date: $(ago 70)
name: Iris Valley
roast_date: $(ago 72)
status: shelf
stocked: 1
last_added: $(ago 70)
last_removed: $(ago 30)
" "| $(ago 70) | $(ago 72) | 250 | 18 | $(ago 30) |
"
# The same name in both folders. No fix: keep one by hand.
bean "$shelf/Moss Creek.md" "date: $(ago 25)
name: Moss Creek
roast_date: $(ago 26)
status: shelf
stocked: 1
last_added: $(ago 25)
" "| $(ago 25) | $(ago 26) | 250 | 20 |  |
"
bean "$archive/Moss Creek.md" "date: $(ago 140)
name: Moss Creek
roast_date: $(ago 141)
status: archived
stocked: 1
last_added: $(ago 140)
last_removed: $(ago 100)
" "| $(ago 140) | $(ago 141) | 250 | 20 | $(ago 100) |
"
# Archived, row 1 ends before it starts. No fix: edit the dates by hand.
bean "$archive/Nettle Point.md" "date: $(ago 260)
name: Nettle Point
roast_date: $(ago 222)
status: archived
stocked: 2
last_added: $(ago 220)
last_removed: $(ago 180)
" "| $(ago 260) | $(ago 262) | 250 | 20 | $(ago 270) |
| $(ago 220) | $(ago 222) | 250 | 21 | $(ago 180) |
"
# Archived, last_removed a day off the last row's end. No fix.
bean "$archive/Lark Field.md" "date: $(ago 130)
name: Lark Field
roast_date: $(ago 131)
status: archived
stocked: 1
last_added: $(ago 130)
last_removed: $(ago 96)
" "| $(ago 130) | $(ago 131) | 250 | 20 | $(ago 95) |
"
# On the shelf with the log heading twice: unreadable. No fix.
bean "$shelf/Heron Pass.md" "date: $(ago 15)
name: Heron Pass
roast_date: $(ago 16)
status: shelf
stocked: 1
last_added: $(ago 15)
" "| $(ago 15) | $(ago 16) | 250 | 20 |  |

## Log
"

# Brewers.
for brewer in V60 AeroPress "Kalita Wave"; do
    printf -- '---\ndate: %s\nname: %s\n---\n' "$(ago 400)" "$brewer" | write "Coffee/Brewers/$brewer.md"
done

# Captures from before #83: numbers quoted. With a form dose of 18 or 18.0,
# priors agree with the first and not the second.
write "Coffee/Brews/$(ago 20)-081500.md" <<EOF
---
date: $(ago 20)
brew_method: Pour Over
bean: "[[Huila Pink Bourbon]]"
brewer: "[[V60]]"
dose_g: "18.0"
yield_g: "300"
rating: "4"
---
EOF
write "Coffee/Brews/$(ago 9)-073000.md" <<EOF
---
date: $(ago 9)
brew_method: Espresso
bean: "[[Kiambu Peaberry]]"
dose_g: "20"
yield_g: "40"
rating: "3"
---
EOF

# Today's journal note, for me (## Log) and todo (## Tasks).
write "Journal/$today.md" <<EOF
# $today

## Log

## Tasks
EOF

# Today's habit note for update mode: comments on two keys (#72), and a
# value over two lines, which the filesystem path must refuse.
write "Habits/$today.md" <<EOF
---
date: $today
stretched: false  # checked by hand
glasses: 3  # water
mood: calm
summary: a long day that
  ran over two lines
---
EOF

mkdir -p "$vault/Gear/100% kit"

# ── 4. POUR_HOME and configs ─────────────────────────────────────────────────
home=$(mktemp -d "${TMPDIR:-/tmp}/pour-qa.XXXXXX")

plugin="$vault/.obsidian/plugins/obsidian-local-rest-api/data.json"
port_line="# api_port: no Local REST API plugin in this vault, so filesystem only"
api_key=""
if [[ -f "$plugin" ]]; then
    read -r api_key port < <(python3 -c '
import json, sys
d = json.load(open(sys.argv[1]))
print(d.get("apiKey", ""), d.get("port", 27124))' "$plugin")
    port_line="api_port = $port"
    if [[ -z "$api_key" ]]; then
        warn "the vault's Local REST API plugin has no key yet; Pour will use the filesystem"
    fi
    if [[ "$port" == 27124 ]]; then
        warn "the plugin uses the default port 27124. If a vault you use runs the plugin too, give this one its own port (Settings > Local REST API) and rerun"
    fi
else
    warn "no Local REST API plugin in $vault/.obsidian; Pour will use the filesystem"
fi

# render <template> <out> [<find> <replace>]...: fill in the vault and port,
# then any extra literal replacements.
render() {
    python3 - "$vault" "$port_line" "$@" <<'PY'
import sys
vault, port_line, src, out, *pairs = sys.argv[1:]
text = open(src).read().replace("@VAULT@", vault).replace("@API_PORT_LINE@", port_line)
for find, replace in zip(pairs[::2], pairs[1::2]):
    assert find in text, find
    text = text.replace(find, replace)
open(out, "w").write(text)
PY
}
render "$assets/config.toml" "$home/config.toml"
render "$assets/config-0.4.0.toml" "$home/config-0.4.0.toml"
# `order` on a text field: must fail to load.
render "$assets/config-0.4.0.toml" "$home/config-bad-order.toml" \
    'prompt = "Grinder"' $'prompt = "Grinder"\norder = "recent"'
# A `~` base path (#87): load-check only, never capture with it.
render "$assets/config-0.4.0.toml" "$home/config-tilde.toml" \
    "base_path = '$vault'" "base_path = '~/pour-qa-vault'"

if [[ -n "$api_key" ]]; then
    umask 077
    printf 'api_key = "%s"\n' "$api_key" >"$home/secrets.toml"
fi

cat >"$home/env.sh" <<EOF
export POUR_HOME='$home'
export POUR_CONFIG='$home/config.toml'
unset POUR_API_KEY
EOF

cat <<EOF

Seeded $vault for $today.
POUR_HOME is $home.

Run:
  source '$home/env.sh'
  pour

Other configs, one command each:
  POUR_CONFIG='$home/config-0.4.0.toml' pour      # loads, captures
  POUR_CONFIG='$home/config-bad-order.toml' pour  # fails: order on a text field
  POUR_CONFIG='$home/config-tilde.toml' pour x    # load check only (#87)
EOF
