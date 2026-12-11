# Homestead Requests – Design (short)

## Intent

The user wants every Homestead request handled automatically instead of
tapping through each one. "All requests" includes crafting missing materials,
not only delivering what is already in stock (variant B, chosen 2026-12-11).

## Goals

- New action "Homestead Requests" (de: "Homestead-Aufträge"): a dashboard card
  next to Forge Equipment and a selectable Daily routine step.
- Flow: enter the Homestead from the world, collect the mine, open Requests,
  pick the requester with the most Wish Points, Quick Select, Deliver.
- Missing material: go to the workshop and craft in x10 mode; missing
  ingredients are smelted/shaped/refined first. Then back to Requests until
  nothing is deliverable. Finish back in the world.
- Craft stop limit in the action settings: "Item count" (default 80) or
  "Stamina down to" (default 4000). Stamina is trusted only when two reads
  agree.
- Dashboard counter "Requests delivered".

## Non-goals and anti-goals

- No call into the old Python program; ADBHelper stays Python-free.
- Never loop forever: stop after two "Insufficient resources" blocks and
  respect fixed loop limits (outer 15, inner 25) as in the Python original.
- Never commit emulator captures; they stay in `D:\Testumgebung\ADBHelper-Captures`.

## Approaches

- **Port the Python Homestead Orders Helper to Rust, wired like Forge
  Equipment (picked).** Reuses the proven flow, the existing templates in
  `assets/AFKJourney/homestead/` and the app's action plumbing.
- Run the Python helper: ruled out, the app ships without Python.
- Delivery only (variant A): rejected by the user, it leaves requests undone.

## Decided details

- All texts go through `tr!` (en/de).
- Pure logic (request choice, Wish Point and Stamina parsing, stop limit) gets
  unit tests; screen detection is checked against private emulator captures
  taken after the user's go.

## Left to the builder

- Templates come from the Python program; any that no longer match the
  current game get replaced from new captures.
