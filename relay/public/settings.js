// Settings view of the phone page (spec §6.4): pure render and read functions.
// Wire shapes follow src/remote/settings_msg.rs; the PC rejects a `v` with a
// missing or an extra field, so the read functions always build the complete
// area. Every PC-provided string goes through textContent or `value`.

export const ACTION_IDS = [
  "afk_stages",
  "legend_trial",
  "union_campaign",
  "duras_trials",
  "arena",
  "supreme_arena",
  "dream_realm",
];
const BATTLE_ACTIONS = ["afk_stages", "legend_trial", "union_campaign", "duras_trials"];
const OPPONENTS = ["left", "middle", "right"];
const TOWERS = ["towerLightbearer", "towerWilder", "towerGraveborn", "towerMauler"];

export const MAX_ROUTINES = 10;
export const NAME_MAX_CHARS = 30;

/** The PC's limits (src/settings_limits.rs); the PC still checks them. */
export const LIMITS = {
  arena: [1, 5],
  supreme: [1, 10],
  max_formations: [1, 10],
  attempts_per_formation: [1, 10],
  battle_limit: [1, 30],
  purchases: [1, 10],
  diamond_budget: [0, 5000],
  emporium: [0, 100000],
};

const DEFAULT_EMPORIUM = { diamonds: 0, pal_coins: 0, dream_fragments: 0, full_price_affinity: false };
const DEFAULT_DIAMOND = { purchases: 1, budget: 50 };

// Field references of each rendered form, keyed by its container.
const forms = new WeakMap();

/** Every user edit of a form (typing, toggling, picking, moving a step) calls its listeners. */
function watchEdits(form) {
  form.editListeners = [];
  form.edited = () => {
    for (const fn of form.editListeners) fn();
  };
  for (const control of form.controls) {
    control.addEventListener("input", form.edited);
    control.addEventListener("change", form.edited);
  }
  return form;
}

/**
 * Calls `fn` on every user edit of the form in `container` (until it is
 * rendered again). app.js uses it to drop a pending refresh, so a refresh
 * never overwrites edits the user made after a save.
 */
export function onFormEdit(container, fn) {
  const form = forms.get(container);
  if (form) form.editListeners.push(fn);
}

const isObj = (value) => !!value && typeof value === "object" && !Array.isArray(value);
const isStr = (value) => typeof value === "string";

function node(doc, tag, className, text) {
  const el = doc.createElement(tag);
  if (className) el.className = className;
  if (text !== undefined) el.textContent = text;
  return el;
}

function button(doc, text, className, onClick) {
  const el = node(doc, "button", className, text);
  el.type = "button";
  el.addEventListener("click", onClick);
  return el;
}

function checkbox(doc, parent, text, checked, controls) {
  const label = node(doc, "label", "check");
  const input = doc.createElement("input");
  input.type = "checkbox";
  input.checked = checked === true;
  label.appendChild(input);
  label.appendChild(node(doc, "span", "", text));
  parent.appendChild(label);
  controls.push(input);
  return input;
}

function number(doc, parent, text, value, [min, max], controls) {
  const label = node(doc, "label", "field");
  label.appendChild(node(doc, "span", "", text));
  const input = doc.createElement("input");
  input.type = "number";
  input.inputMode = "numeric";
  input.min = String(min);
  input.max = String(max);
  input.step = "1";
  input.value = Number.isInteger(value) ? String(value) : "";
  label.appendChild(input);
  parent.appendChild(label);
  controls.push(input);
  return input;
}

function section(doc, parent, title) {
  const box = node(doc, "div", "form-section");
  if (title) box.appendChild(node(doc, "h3", "", title));
  parent.appendChild(box);
  return box;
}

/** An integer from a number field, NaN for anything else (caught by the checks). */
function readInt(input) {
  const text = String(input.value ?? "").trim();
  const value = Number(text);
  return text !== "" && Number.isInteger(value) ? value : Number.NaN;
}

const inRange = (value, [min, max]) => Number.isInteger(value) && value >= min && value <= max;

// ---------------------------------------------------------------- list

/**
 * The settings start page: the actions, the Daily and "My routines" with
 * "New" (disabled at 10 routines). `opts.onOpen` gets
 * `{kind:"action",id} | {kind:"daily"} | {kind:"routine",id} | {kind:"new"}`;
 * `opts.labelOf(id)` names an action (the PC's label).
 */
export function renderSettingsList(container, settings, t, opts = {}) {
  const doc = container.ownerDocument;
  const open = (target) => () => opts.onOpen && opts.onOpen(target);
  const labelOf = (id) => {
    const label = opts.labelOf ? opts.labelOf(id) : null;
    return isStr(label) && label ? label : id;
  };
  const parts = [];

  parts.push(node(doc, "h3", "", t("settingsActions")));
  const actions = node(doc, "div", "actions");
  const present = isObj(settings && settings.actions) ? settings.actions : {};
  for (const id of ACTION_IDS) {
    if (!isObj(present[id])) continue;
    actions.appendChild(button(doc, labelOf(id), "", open({ kind: "action", id })));
  }
  parts.push(actions);

  parts.push(button(doc, t("dailyRoutine"), "wide", open({ kind: "daily" })));

  parts.push(node(doc, "h3", "", t("myRoutines")));
  const routines = Array.isArray(settings && settings.routines)
    ? settings.routines.filter((r) => isObj(r) && Number.isInteger(r.id) && isStr(r.name))
    : [];
  if (routines.length) {
    const list = node(doc, "div", "actions");
    for (const r of routines) {
      list.appendChild(button(doc, r.name, "", open({ kind: "routine", id: r.id })));
    }
    parts.push(list);
  } else {
    parts.push(node(doc, "p", "muted", t("noRoutines")));
  }
  const add = button(doc, t("newRoutine"), "wide", open({ kind: "new" }));
  add.disabled = routines.length >= MAX_ROUTINES;
  parts.push(add);
  parts.push(node(doc, "p", "muted", t("routineCount", { count: routines.length, max: MAX_ROUTINES })));

  container.replaceChildren(...parts);
}

// ---------------------------------------------------------------- action forms

/** The form for one action's settings, filled from `values` (its `actions` entry). */
export function renderActionForm(container, actionId, values, t) {
  const doc = container.ownerDocument;
  const v = isObj(values) ? values : {};
  const controls = [];
  const fields = {};
  const body = node(doc, "div", "form");

  if (actionId === "afk_stages") {
    const box = section(doc, body, t("stageSelection"));
    fields.season = checkbox(doc, box, t("seasonStages"), v.season, controls);
    fields.normal = checkbox(doc, box, t("normalStages"), v.normal, controls);
  } else if (actionId === "legend_trial") {
    const box = section(doc, body, t("factionTowers"));
    const towers = Array.isArray(v.towers) ? v.towers : [];
    fields.towers = TOWERS.map((key, i) => checkbox(doc, box, t(key), towers[i], controls));
  } else if (actionId === "duras_trials") {
    const box = section(doc, body, t("dailySweeps"));
    fields.sweep = checkbox(doc, box, t("sweepWhenAvailable"), v.sweep, controls);
  } else if (actionId === "arena") {
    const box = section(doc, body, "");
    fields.attempts = number(doc, box, t("dailyAttempts"), v.attempts, LIMITS.arena, controls);
    fields.claim_free = checkbox(doc, box, t("claimFree"), v.claim_free, controls);
  } else if (actionId === "supreme_arena") {
    const box = section(doc, body, "");
    fields.attempts = number(doc, box, t("maxBattles"), v.attempts, LIMITS.supreme, controls);
    const label = node(doc, "label", "field");
    label.appendChild(node(doc, "span", "", t("opponent")));
    const select = doc.createElement("select");
    for (const side of OPPONENTS) {
      const option = node(doc, "option", "", t(`opponent_${side}`));
      option.value = side;
      select.appendChild(option);
    }
    select.value = OPPONENTS.includes(v.opponent) ? v.opponent : "left";
    label.appendChild(select);
    box.appendChild(label);
    controls.push(select);
    fields.opponent = select;
  } else if (actionId === "dream_realm") {
    const box = section(doc, body, "");
    fields.battle_limit = number(doc, box, t("maxBattlesPerRun"), v.battle_limit, LIMITS.battle_limit, controls);
    fields.spend_gold = checkbox(doc, box, t("spendGold"), v.spend_gold, controls);
  }

  if (BATTLE_ACTIONS.includes(actionId)) {
    const b = isObj(v.battle) ? v.battle : {};
    const box = section(doc, body, t("battleOptions"));
    fields.battle = {
      suggested: checkbox(doc, box, t("suggested"), b.suggested, controls),
      current_first: checkbox(doc, box, t("currentFirst"), b.current_first, controls),
      skip_manual: checkbox(doc, box, t("skipManual"), b.skip_manual, controls),
      max_formations: number(doc, box, t("maxFormations"), b.max_formations, LIMITS.max_formations, controls),
      attempts_per_formation: number(
        doc, box, t("attemptsPerFormation"), b.attempts_per_formation, LIMITS.attempts_per_formation, controls,
      ),
    };
  }

  forms.set(container, watchEdits({ kind: "action", actionId, fields, controls, locked: false }));
  container.replaceChildren(body);
}

function readBattle(f) {
  return {
    suggested: f.suggested.checked === true,
    current_first: f.current_first.checked === true,
    skip_manual: f.skip_manual.checked === true,
    max_formations: readInt(f.max_formations),
    attempts_per_formation: readInt(f.attempts_per_formation),
  };
}

/** The complete `v` of `set_action` for the form in `container`. */
export function readActionForm(container, actionId) {
  const form = forms.get(container);
  if (!form || form.kind !== "action" || form.actionId !== actionId) return null;
  const f = form.fields;
  switch (actionId) {
    case "afk_stages":
      return { season: f.season.checked === true, normal: f.normal.checked === true, battle: readBattle(f.battle) };
    case "legend_trial":
      return { towers: f.towers.map((input) => input.checked === true), battle: readBattle(f.battle) };
    case "union_campaign":
      return { battle: readBattle(f.battle) };
    case "duras_trials":
      return { sweep: f.sweep.checked === true, battle: readBattle(f.battle) };
    case "arena":
      return { attempts: readInt(f.attempts), claim_free: f.claim_free.checked === true };
    case "supreme_arena":
      return { attempts: readInt(f.attempts), opponent: f.opponent.value };
    case "dream_realm":
      return { battle_limit: readInt(f.battle_limit), spend_gold: f.spend_gold.checked === true };
    default:
      return null;
  }
}

function rangeError(t, label, value, range) {
  return inRange(value, range) ? "" : t("outOfRange", { field: label, min: range[0], max: range[1] });
}

/** "" when `v` is fine for `actionId`, otherwise the text to show. */
export function checkAction(actionId, v, t) {
  if (!isObj(v)) return t("invalidValue");
  const errors = [];
  if (actionId === "afk_stages" && !v.season && !v.normal) errors.push(t("needStages"));
  if (actionId === "arena") errors.push(rangeError(t, t("dailyAttempts"), v.attempts, LIMITS.arena));
  if (actionId === "supreme_arena") {
    errors.push(rangeError(t, t("maxBattles"), v.attempts, LIMITS.supreme));
    if (!OPPONENTS.includes(v.opponent)) errors.push(t("invalidValue"));
  }
  if (actionId === "dream_realm") {
    errors.push(rangeError(t, t("maxBattlesPerRun"), v.battle_limit, LIMITS.battle_limit));
  }
  if (BATTLE_ACTIONS.includes(actionId)) {
    const b = isObj(v.battle) ? v.battle : {};
    errors.push(rangeError(t, t("maxFormations"), b.max_formations, LIMITS.max_formations));
    errors.push(rangeError(t, t("attemptsPerFormation"), b.attempts_per_formation, LIMITS.attempts_per_formation));
  }
  return errors.filter(Boolean).join(" ");
}

// ---------------------------------------------------------------- routine forms

/**
 * The form for the Daily (`custom: false`) or one custom routine
 * (`custom: true`, with a name field). `routine.id` absent means a new one.
 * The "add step" select offers the catalog entries not yet in the list,
 * grouped by the PC's category names; with `custom` only `custom:true` ones.
 */
export function renderRoutineForm(container, routine, catalog, { custom }, t) {
  const doc = container.ownerDocument;
  const r = isObj(routine) ? routine : {};
  const entries = Array.isArray(catalog)
    ? catalog.filter((c) => isObj(c) && isStr(c.id) && isStr(c.label) && isStr(c.category))
    : [];
  const controls = [];
  const fields = {};
  const body = node(doc, "div", "form");

  if (custom) {
    const box = section(doc, body, "");
    const label = node(doc, "label", "field");
    label.appendChild(node(doc, "span", "", t("routineName")));
    const input = doc.createElement("input");
    input.type = "text";
    input.autocomplete = "off";
    input.value = isStr(r.name) ? r.name : "";
    label.appendChild(input);
    box.appendChild(label);
    controls.push(input);
    fields.name = input;
  }

  const stepsBox = section(doc, body, t("steps"));
  if (custom) stepsBox.appendChild(node(doc, "p", "muted", t("noBattles")));
  const list = node(doc, "div", "steps");
  stepsBox.appendChild(list);
  const select = doc.createElement("select");
  select.className = "add-step";
  stepsBox.appendChild(select);

  const emporium = isObj(r.emporium) ? r.emporium : DEFAULT_EMPORIUM;
  const diamond = isObj(r.diamond) ? r.diamond : DEFAULT_DIAMOND;
  const shop = section(doc, body, t("emporiumBudgets"));
  fields.diamonds = number(doc, shop, t("budgetDiamonds"), emporium.diamonds, LIMITS.emporium, controls);
  fields.pal_coins = number(doc, shop, t("budgetPalCoins"), emporium.pal_coins, LIMITS.emporium, controls);
  fields.dream_fragments = number(
    doc, shop, t("budgetDreamFragments"), emporium.dream_fragments, LIMITS.emporium, controls,
  );
  fields.full_price_affinity = checkbox(doc, shop, t("fullPriceAffinity"), emporium.full_price_affinity, controls);
  const hourglass = section(doc, body, t("hourglasses"));
  fields.purchases = number(doc, hourglass, t("dailyPurchases"), diamond.purchases, LIMITS.purchases, controls);
  fields.budget = number(doc, hourglass, t("dailyDiamondBudget"), diamond.budget, LIMITS.diamond_budget, controls);

  const form = {
    kind: "routine",
    custom: !!custom,
    id: Number.isInteger(r.id) ? r.id : null,
    steps: Array.isArray(r.steps) ? r.steps.filter(isStr) : [],
    fields,
    controls,
    locked: false,
    redraw: null,
  };
  const labelOf = (id) => {
    const found = entries.find((c) => c.id === id);
    return found ? found.label : id;
  };

  form.redraw = () => {
    const rows = form.steps.map((id, index) => {
      const row = node(doc, "div", "step");
      row.appendChild(node(doc, "span", "step-label", labelOf(id)));
      const move = (to) => () => {
        const [step] = form.steps.splice(index, 1);
        form.steps.splice(to, 0, step);
        form.redraw();
        form.edited();
      };
      const up = button(doc, t("stepUp"), "small", move(index - 1));
      up.disabled = form.locked || index === 0;
      const down = button(doc, t("stepDown"), "small", move(index + 1));
      down.disabled = form.locked || index === form.steps.length - 1;
      const remove = button(doc, t("stepRemove"), "small", () => {
        form.steps.splice(index, 1);
        form.redraw();
        form.edited();
      });
      remove.disabled = form.locked;
      row.appendChild(up);
      row.appendChild(down);
      row.appendChild(remove);
      return row;
    });
    if (!rows.length) rows.push(node(doc, "p", "muted", t("routineEmpty")));
    list.replaceChildren(...rows);

    const first = node(doc, "option", "", t("addStep"));
    first.value = "";
    const options = [first];
    const groups = new Map();
    for (const c of entries) {
      if ((custom && c.custom !== true) || form.steps.includes(c.id)) continue;
      let group = groups.get(c.category);
      if (!group) {
        group = doc.createElement("optgroup");
        group.label = c.category;
        groups.set(c.category, group);
        options.push(group);
      }
      const option = node(doc, "option", "", c.label);
      option.value = c.id;
      group.appendChild(option);
    }
    select.replaceChildren(...options);
    select.value = "";
    select.disabled = form.locked || groups.size === 0;
  };
  select.addEventListener("change", () => {
    const id = select.value;
    if (id && !form.steps.includes(id) && entries.some((c) => c.id === id)) form.steps.push(id);
    form.redraw();
    form.edited();
  });

  form.redraw();
  forms.set(container, watchEdits(form));
  container.replaceChildren(body);
}

/** The complete `v` of `set_daily` or `set_routine` for the form in `container`. */
export function readRoutineForm(container) {
  const form = forms.get(container);
  if (!form || form.kind !== "routine") return null;
  const f = form.fields;
  const v = {};
  if (form.custom) {
    if (form.id !== null) v.id = form.id;
    v.name = String(f.name.value ?? "").trim();
  }
  v.steps = [...form.steps];
  v.emporium = {
    diamonds: readInt(f.diamonds),
    pal_coins: readInt(f.pal_coins),
    dream_fragments: readInt(f.dream_fragments),
    full_price_affinity: f.full_price_affinity.checked === true,
  };
  v.diamond = { purchases: readInt(f.purchases), budget: readInt(f.budget) };
  return v;
}

/** "" when the routine `v` is fine, otherwise the text to show. */
export function checkRoutine(v, { custom }, t) {
  if (!isObj(v) || !isObj(v.emporium) || !isObj(v.diamond)) return t("invalidValue");
  const errors = [];
  if (custom) {
    const name = isStr(v.name) ? v.name.trim() : "";
    const chars = [...name].length;
    // Same rule as the PC: 1-30 characters after trim, no control characters.
    if (chars < 1 || chars > NAME_MAX_CHARS || /[\u0000-\u001f\u007f-\u009f]/.test(name)) {
      errors.push(t("badName", { max: NAME_MAX_CHARS }));
    }
  }
  errors.push(rangeError(t, t("budgetDiamonds"), v.emporium.diamonds, LIMITS.emporium));
  errors.push(rangeError(t, t("budgetPalCoins"), v.emporium.pal_coins, LIMITS.emporium));
  errors.push(rangeError(t, t("budgetDreamFragments"), v.emporium.dream_fragments, LIMITS.emporium));
  errors.push(rangeError(t, t("dailyPurchases"), v.diamond.purchases, LIMITS.purchases));
  errors.push(rangeError(t, t("dailyDiamondBudget"), v.diamond.budget, LIMITS.diamond_budget));
  return errors.filter(Boolean).join(" ");
}

/**
 * After an ok ack: should the form re-open once more on the next `settings`?
 * Only while the PC's `settings` for this save has not arrived yet, that is
 * no message newer than the one shown at submit (`at` = {s, rev}) came in.
 * The worker usually publishes `settings` before the ack, so this is often
 * false; a flag left armed would later wipe unrelated edits.
 */
export function awaitRefresh(at, now) {
  return !!at && !!now && at.s === now.s && !(now.rev > at.rev);
}

/** Locks or unlocks every control of the form in `container` (busy, saving). */
export function setFormDisabled(container, disabled) {
  const form = forms.get(container);
  if (!form) return;
  form.locked = !!disabled;
  for (const control of form.controls) control.disabled = form.locked;
  if (form.redraw) form.redraw();
}
