"use strict";

const $ = id => document.getElementById(id);
const element = (tag, text, className) => {
  const node = document.createElement(tag);
  if (text) node.textContent = text;
  if (className) node.className = className;
  return node;
};

const strokes = {
  stack: "M2 7l10-5 10 5-10 5z M2 12l10 5 10-5 M2 17l10 5 10-5",
  file: "M5 3h6l2 3h8v14H3V3z M3 9h18",
  search: "M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0 M15 15l6 6",
  undo: "M9 5l-6 6 6 6 M3 11h11q7 0 7 8",
  pages: "M3 4h18v16H3z M3 9h18 M9 4v5",
  database: "M3 6a9 3 0 1 1 18 0 9 3 0 1 1-18 0 M3 6v12a9 3 0 0 0 18 0V6 M3 12a9 3 0 0 0 18 0",
  network: "M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0 M2 12h20 M12 2q-8 10 0 20 8-10 0-20",
  services: "M3 4h18v6H3z M3 14h18v6H3z M6 7h1 M6 17h1",
  tags: "M3 3h9l10 10-9 9L3 12z M9 8a1 1 0 1 1-2 0 1 1 0 1 1 2 0",
  help: "M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0 M9 9a3 3 0 1 1 5 2q-2 1-2 3 M12 17v.1",
  menu: "M3 6h18M3 12h18M3 18h18",
  keyboard: "M2 5h20v14H2z M6 9h.1 M10 9h.1 M14 9h.1 M18 9h.1 M6 12h.1 M10 12h.1 M14 12h.1 M18 12h.1 M9 15h6",
  collapse: "M7 3l5 5 5-5 M7 21l5-5 5 5",
  saved: "M9 4H5a2 2 0 0 0-2 2v13h18V6l-3-3H9v6h6V3 M8 19v-6h8v6",
  upload: "M4 15v5h16v-5 M12 3v12 M7 8l5-5 5 5",
  download: "M4 15v5h16v-5 M12 3v12 M7 10l5 5 5-5",
  left: "M15 6l-6 6 6 6", right: "M9 6l6 6-6 6", down: "M6 9l6 6 6-6",
  check: "M5 12l4 4L19 6", cross: "M6 6l12 12M6 18L18 6",
  clock: "M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0M12 6v6l4 2",
  more: "M5 12h.4M12 12h.4M19 12h.4",
  pencil: "M3 21l1-5L17 3l4 4L8 20zM14 6l4 4",
  skip: "M5 5v14l11-7zM19 5v14",
  toggle: "M8 6h8a6 6 0 0 1 0 12H8A6 6 0 0 1 8 6 M18 12a2 2 0 1 1-4 0 2 2 0 0 1 4 0",
  image: "M3 3h18v18H3zM3 17l6-6 4 4 3-3 5 5M16 8h.4",
  inbox: "M3 12l3-7h12l3 7v7H3zM3 12h5l2 3h4l2-3h5"
};
function icon(name) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("aria-hidden", "true");
  const path = document.createElementNS(svg.namespaceURI, "path");
  path.setAttribute("d", strokes[name] || strokes.stack);
  path.setAttribute("fill", "none");
  path.setAttribute("stroke", "currentColor");
  path.setAttribute("stroke-linecap", "round");
  path.setAttribute("stroke-linejoin", "round");
  path.setAttribute("stroke-width", name === "more" ? 3 : 1.8);
  svg.append(path);
  return svg;
}
document.querySelectorAll("[data-icon]").forEach(el => el.append(icon(el.dataset.icon)));
const symbols = { pending: "inbox", "page tabs": "pages", "media viewer": "image", thumbnails: "image",
  "selection tags": "tags", "search predicates": "search", "gallery downloader": "download", watcher: "clock" };
const capitalize = text => text[0].toUpperCase() + text.slice(1);
const labels = { pending: "Unreviewed", keep: "Keep", remove: "Remove", later: "Later" };
const choices = ["keep", "remove", "later"];
const format = "hydrus-rs/menu-triage/v1";
const key = path => JSON.stringify(path);
const entries = menuEntries.map((row, index) => ({ ...row, index, id: key(row.path) }));
const catalogue = new Map(entries.map(row => [row.id, row]));
const reviews = new Map();
const expanded = new Set();
const historyStack = [];
let current = entries[0];
let filter = "";
let storageOK = true;
let lastSaved = null;

function warn(message) {
  $("warning").textContent = message;
  $("warning").hidden = false;
}

function storageFailure() {
  storageOK = false;
  $("saved").textContent = "Unsaved";
  warn("Browser storage is unavailable or damaged. Export your decisions before closing this tab.");
}

function snapshot() {
  return { format, current: current?.path ?? null, autoAdvance: $("auto").checked, reviews: [...reviews.values()] };
}
function save() {
  if (!storageOK) return;
  try {
    // Navigation also saves the cursor. A stale tab must never replace newer reviews.
    if (localStorage.getItem(format) !== lastSaved) {
      storageOK = false;
      $("saved").textContent = "Unsaved";
      warn("Progress changed in another tab. Saving here is paused. Export any changes you want to keep before reloading.");
      return;
    }
    const value = JSON.stringify(snapshot());
    localStorage.setItem(format, value);
    lastSaved = value;
  } catch { storageFailure(); }
}

// Never identify an entry by its position. A regenerated tree may reorder or
// retire items. Keep unmatched reviews in exports so their notes survive.
function decode(text) {
  const data = JSON.parse(text);
  const validPath = path => Array.isArray(path) && path.length >= 2 && path.every(part => typeof part === "string" && part);
  if (data.format !== format || !Array.isArray(data.reviews) ||
      (data.current !== null && !validPath(data.current)) || typeof data.autoAdvance !== "boolean") throw Error();
  const records = new Map();
  for (const { path, choice, notes, kind, command } of data.reviews) {
    if (!validPath(path) || records.has(key(path)) || ![null, ...choices].includes(choice) ||
        typeof notes !== "string" || typeof command !== "string" || typeof kind !== "string") throw Error();
    records.set(key(path), { path, choice, notes, kind, command });
  }
  return { records, auto: data.autoAdvance, cursor: catalogue.get(key(data.current)) };
}
function restore({ records, cursor, auto }) {
  for (const [id, review] of records) reviews.set(id, review);
  current = cursor || entries.find(row => !reviews.get(row.id)?.choice);
  $("auto").checked = auto;
  filter = current ? "" : "pending";
  historyStack.length = 0;
}
try {
  lastSaved = localStorage.getItem(format);
  if (lastSaved) restore(decode(lastSaved));
} catch { storageFailure(); }

function status(row) { return reviews.get(row.id)?.choice || "pending"; }
function write(row, choice, notes) {
  const { id, path, command, kind } = row;
  if (choice || notes) reviews.set(id, { path, command, kind, choice, notes });
  else reviews.delete(id);
}
function dot(choice) {
  const marker = element("i", null, "dot " + choice);
  marker.style.setProperty("--tone", "var(--" + choice + ")");
  marker.title = labels[choice];
  return marker;
}
function candidates() { return entries.filter(row => !filter || status(row) === filter); }
function next(rows, after, wrap) {
  return rows.find(row => row.index > after.index) || (wrap ? rows[0] : null);
}
function show(row, resetFilter = false) {
  if (resetFilter) filter = "";
  current = row;
  document.body.classList.remove("browsing");
  render();
  save();
}
function decide(rows, choice) {
  historyStack.push({ current, filter, before: rows.map(row => [row, reviews.get(row.id)?.choice ?? null]) });
  for (const row of rows) write(row, choice, reviews.get(row.id)?.notes || "");
  const advance = choice && ($("auto").checked || rows.length > 1);
  let queue = candidates();
  if (advance && !filter) queue = queue.filter(row => status(row) === "pending");
  if (advance || !queue.includes(current)) {
    if (!queue.length && !filter) filter = "pending";
    show(next(queue, current, true));
  } else show(current);
}
function undo() {
  const previous = historyStack.pop();
  if (!previous) return;
  for (const [row, choice] of previous.before) write(row, choice, reviews.get(row.id)?.notes || "");
  filter = previous.filter;
  show(previous.current);
}

function renderProgress() {
  const counts = { pending: 0, keep: 0, remove: 0, later: 0 };
  for (const row of entries) counts[status(row)]++;
  const done = entries.length - counts.pending;
  $("counter").replaceChildren(element("b", done + " of " + entries.length), " reviewed");
  $("track").replaceChildren();
  $("filters").replaceChildren();
  for (const choice of [...choices, "pending"]) {
    if (choice !== "pending") {
      const segment = element("div");
      segment.style.width = (counts[choice] / entries.length * 100) + "%";
      segment.style.setProperty("--tone", "var(--" + choice + ")");
      $("track").append(segment);
    }
    const button = element("button");
    button.append(dot(choice), labels[choice], element("b", String(counts[choice])));
    button.setAttribute("aria-pressed", choice === filter);
    button.title = choice === filter ? "Show all entries" : "Filter by " + labels[choice];
    button.onclick = () => {
      filter = choice === filter ? "" : choice;
      const rows = candidates();
      show(rows.includes(current) ? current : rows[0]);
    };
    $("filters").append(button);
  }
}

function leafButton(row, search = false) {
  const button = element("button", null, search ? "result" : "");
  const text = capitalize(row.path.at(-1));
  button.title = row.path.join(" › ");
  if (search) button.append(element("small",row.path.slice(0,-1).join(" › ")));
  else button.append(dot(status(row)));
  button.append(element("span",text));
  if (row === current) button.setAttribute("aria-current", "true");
  button.onclick = () => {
    $("search").value = "";
    show(row, true);
  };
  return button;
}

function branch(container, rows, depth) {
  const groups = new Map();
  for (const row of rows) {
    const part = row.path[depth];
    if (!groups.has(part)) groups.set(part, []);
    groups.get(part).push(row);
  }
  for (const [part, items] of groups) {
    const first = items[0];
    if (first.path.length === depth + 1) {
      container.append(leafButton(first));
      continue;
    }
    const id = key(first.path.slice(0, depth+1));
    const button = element("button", null, "group");
    const open = expanded.has(id);
    button.setAttribute("aria-expanded", open);
    button.title = capitalize(part);
    if (items.includes(current)) button.classList.add("inside");
    if (!depth) button.append(icon(symbols[part] || part));
    button.append(element("span", capitalize(part)));
    const count = items.filter(row => status(row) !== "pending").length;
    button.append(element("small", count + "/" + items.length), icon(open ? "down" : "right"));
    button.onclick = () => {
      if (open) expanded.delete(id);
      else expanded.add(id);
      renderTree();
    };
    container.append(button);
    if (open) {
      const children = element("div", null, "children");
      branch(children, items, depth+1);
      container.append(children);
    }
  }
}
function renderTree(reveal = false) {
  const tree = $("tree");
  tree.replaceChildren();
  const query = $("search").value.trim().toLowerCase();
  if (query) {
    const results = entries.filter(row => row.path.join(" ").toLowerCase().includes(query));
    tree.append(element("h2", results.length + " results"));
    for (const row of results) tree.append(leafButton(row, true));
  } else {
    if (reveal && current) {
      for (let n = 1; n < current.path.length; n++) expanded.add(key(current.path.slice(0,n)));
    }
    tree.append(element("h2","Menu bar"));
    branch(tree, entries.filter(row => row.bar), 0);
    tree.append(element("h2","Context menus"));
    branch(tree, entries.filter(row => !row.bar), 0);
    if (reveal) tree.querySelector("[aria-current]")?.scrollIntoView({block:"nearest"});
  }
}

function symbol(row) {
  if (row.kind === "Toggle") return "toggle";
  if (row.command === "ImportFiles") return "download";
  return symbols[row.path[0]] || row.path[0];
}

function renderCard(rows) {
  const { path, kind, command, id } = current;
  const index = rows.indexOf(current);
  const decision = status(current);
  $("position").textContent = (filter ? labels[filter] : "Entry") + " " + (index+1) + " of " + rows.length;
  $("prev").disabled = index === 0;
  $("next").disabled = index === rows.length-1;
  $("skip").disabled = rows.length < 2;
  $("path").replaceChildren(icon(current.bar ? "menu" : "stack"), current.bar ? "Menu bar" : "Context menu");
  for (const part of path.slice(0,-1)) $("path").append(icon("right"), element("b", capitalize(part)));
  $("symbol").replaceChildren(icon(symbol(current)));
  $("title").textContent = capitalize(path.at(-1));
  $("metadata").replaceChildren(kind, dot(decision), labels[decision]);
  $("metadata").title = command;
  $("notes").value = reviews.get(id)?.notes || "";
  $("clear").hidden = decision === "pending";
  for (const button of $("choices").children) {
    button.setAttribute("aria-pressed", button.dataset.choice === decision);
  }
  const future = rows.slice(index+1).filter(row => filter || !$("auto").checked || status(row) === "pending");
  $("upcoming").hidden = !future.length;
  $("queue").replaceChildren();
  for (const row of future.slice(0,3)) {
    const button = element("button");
    button.append(icon(symbol(row)), capitalize(row.path.at(-1)),
      element("span",row.path.slice(0,-1).map(capitalize).join(" › ")), icon("right"));
    button.onclick = () => show(row);
    $("queue").append(button);
  }
}
function render() {
  renderProgress();
  renderTree(true);
  $("undo").disabled = !historyStack.length;
  $("undo-empty").hidden = !historyStack.length;
  $("empty").hidden = !!current;
  $("review").hidden = !current;
  if (current) renderCard(candidates());
  else {
    $("upcoming").hidden = true;
    $("empty").querySelector("h2").textContent = filter === "pending"
      ? "Every entry has a decision." : "No entries marked “" + labels[filter] + "”";
  }
}

function dialog(title, body) {
  $("dialog").querySelector("h2").textContent = title;
  $("details").replaceChildren(body);
  $("dialog").showModal();
}

$("batch").onclick = () => {
  const parent = current.path.slice(0,-1);
  const body = element("div");
  const scope = element("select");
  scope.setAttribute("aria-label","Menu to review");
  for (let n = parent.length; n > 0; n--) {
    const option = element("option", parent.slice(0,n).map(capitalize).join(" › "));
    option.value = n;
    scope.append(option);
  }
  const message = element("p");
  const buttons = element("div",null,"decisions");
  body.append(scope,message,buttons);
  scope.onchange = () => {
    const prefix = parent.slice(0,Number(scope.value));
    const rows = entries.filter(row => status(row) === "pending" &&
      prefix.every((part,i) => row.path[i] === part));
    message.textContent = rows.length
      ? "Apply one decision to " + rows.length + " unreviewed entries, including submenus. Existing decisions and notes stay as they are."
      : "Every entry in this menu has a decision.";
    buttons.replaceChildren();
    if (!rows.length) return;
    for (const choice of choices) {
      const button = element("button",labels[choice]);
      button.dataset.choice = choice;
      button.onclick = () => { $("dialog").close(); decide(rows,choice); };
      buttons.append(button);
    }
  };
  scope.onchange();
  dialog("Review a whole menu",body);
};
$("notes").oninput = () => {
  write(current,reviews.get(current.id)?.choice ?? null,$("notes").value);
  save();
};
$("auto").onchange = () => { renderCard(candidates()); save(); };
$("clear").onclick = () => decide([current],null);
$("undo").onclick = undo;
$("undo-empty").onclick = undo;
$("all").onclick = () => show(entries.find(row => status(row) === "pending") || entries[0], true);
$("skip").onclick = () => show(next(candidates(), current, true));
$("prev").onclick = () => show(candidates().findLast(row => row.index < current.index));
$("next").onclick = () => show(next(candidates(), current, false));
for (const button of $("choices").children) button.onclick = () => decide([current],button.dataset.choice);
$("collapse").onclick = () => { expanded.clear(); $("search").value = ""; renderTree(); };
$("search").oninput = () => renderTree();
$("browse").onclick = () => { document.body.classList.add("browsing"); renderTree(true); };
$("shade").onclick = () => document.body.classList.remove("browsing");

$("export").onclick = () => {
  const url = URL.createObjectURL(new Blob([JSON.stringify(snapshot(),null,2)], { type: "application/json" }));
  const link = element("a");
  link.href = url;
  link.download = "hydrus-menu-decisions.json";
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
};
$("import").onclick = () => $("file").click();
$("file").onchange = async () => {
  const file = $("file").files[0];
  if (!file) return;
  $("file").value = "";
  let incoming;
  try { incoming = decode(await file.text()); }
  catch {
    dialog("Cannot import this file", "Select a JSON file exported by Menu triage. Your reviews are unchanged.");
    return;
  }
  const ids = [...incoming.records.keys()];
  const conflicts = ids.filter(id => reviews.has(id)).length;
  const retired = ids.filter(id => !catalogue.has(id)).length;
  const body = element("div", "Merge " + ids.length + " records and return to the saved entry? " +
    conflicts + " matching records will be replaced. " + retired + " entries outside this catalogue will be kept in exports.");
  const confirm = element("button","Import decisions","dark");
  confirm.onclick = () => {
    $("dialog").close();
    $("search").value = "";
    restore(incoming);
    show(current);
  };
  body.append(element("br"),confirm);
  dialog("Import decisions",body);
};

$("keys").onclick = () => {
  const body = element("div");
  for (const [label,shortcut] of Object.entries({
    Keep:"K", Remove:"R", "Review later":"L", "Edit notes":"N",
    "Leave notes or search":"Esc", "Previous / next":"← / →", Skip:"S",
    "Undo last decision":"Z", "Search menus":"/", "Keyboard shortcuts":"?"
  })) {
    const line = element("div",label,"row");
    line.append(element("kbd",shortcut));
    body.append(line);
  }
  dialog("Keyboard shortcuts",body);
};
document.addEventListener("keydown", event => {
  if ($("dialog").open || event.isComposing || event.ctrlKey || event.altKey || event.metaKey || event.repeat) return;
  const pressed = event.key.toLowerCase();
  if (pressed === "escape") {
    if (event.target === $("search")) {
      $("search").value = "";
      renderTree(true);
    }
    document.body.classList.remove("browsing");
    event.target.blur();
    return;
  }
  if (event.target.matches("textarea, input:not([type=checkbox])")) return;
  if (pressed === "/") {
    event.preventDefault();
    if (matchMedia("(max-width:850px)").matches) $("browse").click();
    $("search").focus();
    return;
  }
  if (pressed === "?") return $("keys").click();
  if (pressed === "z") return undo();
  if (!current || document.body.classList.contains("browsing") && matchMedia("(max-width:850px)").matches) return;
  if (pressed === "n") { event.preventDefault(); $("notes").focus(); return; }
  const control = { arrowleft:"prev", arrowright:"next", s:"skip" }[pressed];
  if (control) { event.preventDefault(); $(control).click(); }
  const choice = choices.find(value => value[0] === pressed);
  if (choice) decide([current],choice);
});
render();
