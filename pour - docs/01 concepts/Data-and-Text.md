---
tags:
  - concept
  - output
  - frontmatter
aliases:
  - data and text
  - typed frontmatter
date created: Friday, December 11th 2026
date modified: Friday, December 11th 2026
---

# Data and Text

Pour writes two kinds of value into a note, and treats them differently on purpose.

| Where | What it is | Who reads it | How Pour writes it |
|---|---|---|---|
| Frontmatter | data | Obsidian's properties, Dataview, Bases, Pour's own priors | typed by the field, normalized |
| Body, including the archive log and composite tables | text | people | as typed |

## Frontmatter Is Data

A frontmatter value is data. Pour types it by its field and writes it as a typed YAML value, normalized. Obsidian, Dataview and Bases parse `18.0` and `18` to the same number. Pour's priors match a `number` field's values as numbers too, so a form's `18.0` matches a note holding `18` or an older note's `"18.0"`. Pour writes one form of each number, so a new note reads as the same text over the filesystem and over the API.

| Field | Typed | Written |
|---|---|---|
| `number` | `18.0` | `rating: 18` |
| `number` | `1e3` | `weight: 1000` |
| `toggle` | `yes` (over `pour serve`) | `cannabis: true` |
| `counter` on a new note | `=16` | `water: 16` |
| `text` | `16` | `note: "16"` |
| `dynamic_select` | `62` | `varietal: "62"` |

The type comes from the field, never from the value. A `text`, `static_select` or `dynamic_select` value that looks like a number or a boolean is quoted so YAML keeps it a string. A value that doesn't fit its field's type is written as text instead of guessed at. Three paths have no check that would refuse one: a template `number` field, a `number` cell in a composite row sent to `pour serve` ([#86](https://github.com/mads-jm/pour/issues/86)), and a TUI `toggle` whose config `default`, or a hand-edited preset, holds something other than a toggle token, such as `maybe`. From either, Pour writes `about 250` as the plain string it is.

`inf` and `NaN` pass the number check, from `pour serve` or from a config `default` or preset in the TUI, whose number input only takes digits, `.` and `-`. YAML reads them bare as strings, so create mode quotes them. Update mode doesn't yet. It writes `inf` bare, which YAML reads as a string ([#85](https://github.com/mads-jm/pour/issues/85)).

This holds wherever create writes frontmatter: a capture from the TUI or `pour serve`, including the `number` cells of a composite field's frontmatter rows, a note autocreate makes through a template, and the keys a restock sets. Update mode already wrote finite numbers and booleans bare and normalized.

Normalizing has one limit. Pour reads a number as a 64-bit float, so a number past about 15 significant digits is written as the nearest float. `12345678901234567890` lands as `12345678901234567000`, as update mode already writes it. Obsidian and Dataview read both forms as the same value, since they parse numbers into the same kind of float. At the extremes the two transports also read different text for the same note. A `1e21` written as `1000000000000000000000` reads back over the API as `1e21`, because Obsidian sends it as the JSON number `1e+21`. Priors match the two as one number, but the panel shows the text each transport read. [#84](https://github.com/mads-jm/pour/issues/84) tracks whether Pour needs a number type that keeps every digit.

This rests on a rule [[Pour-Types]] already states for an event pour: "the frontmatter is the record and the filename is the identity." A record whose numbers are strings can't be summed or compared by a query.

## Body Text Is for People

Body text is for people, and Pour writes it as typed. A `textarea`, a composite field's table in the body and the archive log's cells keep what was entered, so `18.50` stays `18.50`. One restock can leave a note whose `price` key reads `18.5` while the new row's cell reads `18.50`. Both are right for their reader. The shelf screen reads the log's cells as numbers when it adds them up, so it doesn't need them normalized.

## Pour Never Rewrites What Is There

Pour types the values it writes, and only those. A value already in a note stays as it is until Pour sets that key. There is no migration and no rewrite on read. Archive and restock touch only the keys they set.

So a vault can hold both forms. Notes Pour created before 1.3.0 hold `rating: "4"`, and notes created since hold `rating: 4`. Pour's readers return the same value for either. Dataview does not: a sum or a comparison skips the quoted ones until they're edited by hand, and a query that compares a field as a string (`rating = "4"`) stops matching new notes.

## Why the Line Matters

The alternative to Pour is typing the note in Obsidian, with Templater filling in its shape. Typed that way, `rating: 4` is a number. YAML reads it bare, and Obsidian's property panel writes a number property bare. If Pour wrote `"4"` for the same field, capturing through Pour would give a worse note than typing it by hand, and the user would find out only when a query came up short.

So Pour says what it writes where. Frontmatter gets typed data that queries can use, and body text keeps what you typed. Without that rule written down, each write path decides for itself, and the paths drift apart, as create and update did before 1.3.0.

See [[field-types]] for each field type's output, and the CHANGELOG's 1.3.0 entry for #83 for the upgrade.
