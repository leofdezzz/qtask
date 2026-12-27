// The page of qtask. It asks for the whole state every two seconds and draws what has changed.

import { system, tick as tickSystem } from "/system.js";
import { $, h, icon, pick, setLanguage, language } from "/dom.js";

const PERIOD = 2000;
const KEY = "qtask-key";

let state = null;
/** Seconds to subtract from the focus since the state arrived. */
let stateAt = 0;
let key = "";
let tab = "tasks";
let project = null;
let search = "";
/** The id of the task whose line is being edited. */
let editing = null;
let drawnTasks = "";
let toastTimer;
let previewTimer;
let previewNumber = 0;
let noteTimer;

// Talking to qtask

class WrongKey extends Error {}

async function ask(path, body) {
  const response = await fetch(`/api/${path}`, {
    method: body === undefined ? "GET" : "POST",
    headers: { "X-Key": key, "X-Lang": navigator.language || "en" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const value = await response.json();
  if (response.status === 401) throw new WrongKey();
  if (!response.ok) throw new Error(value.error);
  return value;
}

/** Makes a change and shows the result; returns whether it worked. */
async function change(path, body, message) {
  try {
    receive(await ask(path, body));
    if (message) toast(message, path !== "undo");
    return true;
  } catch (error) {
    fail(error);
    return false;
  }
}

function fail(error) {
  if (error instanceof WrongKey) {
    askKey();
  } else if (error instanceof TypeError) {
    // What `fetch` throws when nobody answers.
    offline(true);
  } else {
    toast(error.message, false);
  }
}

let failures = 0;
async function refresh() {
  // Out of sight there is no hurry, but the first time there has to be something to see.
  if (!key || (document.hidden && state)) return;
  try {
    receive(await ask("state"));
  } catch (error) {
    // A single lost request is not worth a warning.
    if (error instanceof WrongKey || ++failures > 1) fail(error);
  }
}

function receive(value) {
  failures = 0;
  state = value;
  stateAt = performance.now();
  setLanguage(value.language);
  offline(false);
  draw();
}

function offline(is) {
  const banner = $("#offline");
  banner.hidden = !is;
  banner.textContent = pick(
    "qtask does not answer. Is it still open? Trying again…",
    "qtask no responde. ¿Sigue abierto? Reintentando…",
  );
}

// The key comes after the # of the address, and stays in this browser

function takeKey(text) {
  const found = text.includes("#") ? text.slice(text.lastIndexOf("#") + 1) : text;
  return found.trim();
}

function askKey() {
  key = "";
  localStorage.removeItem(KEY);
  for (const main of document.querySelectorAll("main")) main.hidden = main.id !== "key";
  $("#sign").classList.add("locked");
  $("#key h1").textContent = pick("Which qtask is yours?", "¿Cuál es tu qtask?");
  $("#key p").textContent = pick(
    "Paste the whole address, including what follows the #. The panel shows it when you press r, and qtask web when it starts.",
    "Pega la dirección entera, con lo que va detrás de #. El panel la enseña al pulsar r, y qtask web al empezar.",
  );
  $("#key input").placeholder = `${location.origin}/#…`;
  $("#key button").textContent = pick("Open", "Abrir");
  $("#key input").focus();
}

function start(newKey) {
  key = newKey;
  if (!key) return askKey();
  localStorage.setItem(KEY, key);
  $("#sign").classList.remove("locked");
  $("#key").hidden = true;
  refresh();
}

$("#key form").addEventListener("submit", (event) => {
  event.preventDefault();
  start(takeKey($("#key input").value));
});

// Drawing

function draw() {
  document.documentElement.lang = language;
  for (const name of ["tasks", "system"]) {
    $(`#${name}`).hidden = tab !== name;
    const button = $(`#tab-${name}`);
    if (tab === name) button.setAttribute("aria-current", "page");
    else button.removeAttribute("aria-current");
  }
  const late = state.tasks.filter((task) => task.group === "late").length;
  $("#tab-tasks").replaceChildren(
    pick("Tasks", "Tareas"),
    late > 0 ? badge(late, pick(`${late} late`, `${late} atrasadas`)) : "",
  );
  const wrong = state.machines.reduce(
    (sum, machine) => sum + machine.episodes.filter((episode) => !episode.ended).length,
    0,
  );
  $("#tab-system").replaceChildren(
    pick("System", "Sistema"),
    wrong > 0 ? badge("!", pick(`${wrong} warnings`, `${wrong} avisos`)) : "",
  );
  drawFocus();
  if (tab === "tasks") drawTasks();
  else system($("#system"), state, ask, key);
}

function badge(text, title) {
  return h("span", { class: "badge", title, "aria-label": title }, String(text));
}

function show(name) {
  tab = name;
  sessionStorage.setItem("qtask-tab", name);
  if (state) draw();
}
$("#tab-tasks").addEventListener("click", () => show("tasks"));
$("#tab-system").addEventListener("click", () => show("system"));

// Focus

let drawnFocus = "";
function drawFocus() {
  const { focus } = state;
  const isRest = focus.phase !== "work";
  const signature = JSON.stringify([focus.phase, focus.task, focus.running, focus.paused, focus.calling, language]);
  if (signature !== drawnFocus) {
    drawnFocus = signature;
    const act = (action) => () => change("focus", { action });
    const button = (text, action, kind = "quiet") =>
      h("button", { type: "button", class: kind, onclick: act(action) }, text);
    const resting = isRest ? pick("Break", "Descanso") : null;
    const subject = focus.calling
      ? pick("The break is over", "Se acabó el descanso")
      : (resting ?? focus.task ?? "");
    const isIdle = !focus.running && !focus.paused;
    const main = focus.running
      ? button(pick("Pause", "Pausar"), "toggle", "solid")
      : focus.paused
        ? button(pick("Go on", "Seguir"), "toggle", "solid")
        : button(pick("Start focus", "Empezar foco"), "toggle", "solid");
    $("#focus").replaceChildren(
      h("span", { class: "subject", title: subject }, subject),
      h("span", { class: "time" }),
      main,
      isIdle ? "" : isRest
        ? button(pick("Skip", "Saltar"), "skip")
        : button(pick("Stop", "Parar"), "stop"),
    );
  }
  tickFocus();
}

function tickFocus() {
  if (!state) return;
  const { focus } = state;
  const passed = focus.running ? (performance.now() - stateAt) / 1000 : 0;
  const left = Math.max(0, focus.left - passed);
  const text = clock(left);
  const time = $("#focus .time");
  if (time && time.textContent !== text) time.textContent = text;
  const isCounting = focus.running || focus.paused;
  $("#sign").classList.toggle("counting", isCounting);
  $("#progress").style.transform = `scaleX(${isCounting ? 1 - left / focus.length : 0})`;
  const title = focus.calling
    ? pick("The break is over", "Se acabó el descanso")
    : focus.running
      ? `${text} ${focus.phase === "work" ? (focus.task ?? pick("Focus", "Foco")) : pick("Break", "Descanso")}`
      : "qtask";
  if (document.title !== title) document.title = title;
}

function clock(seconds) {
  const whole = Math.ceil(seconds);
  const two = (number) => String(number).padStart(2, "0");
  return `${two(Math.floor(whole / 60))}:${two(whole % 60)}`;
}

// Tasks

function drawTasks() {
  $("#date").textContent = state.date;
  $("#line").placeholder = pick("Call the bank friday at 16:00 @home", "Llamar al banco el viernes a las 16:00 @casa");
  $("#line").setAttribute("aria-label", pick("New task", "Nueva tarea"));
  $("#add button").textContent = pick("Add", "Añadir");
  $("#search").placeholder = pick("Search", "Buscar");
  $("#search").setAttribute("aria-label", pick("Search", "Buscar"));
  $("#note label").textContent = pick("Note", "Nota");
  const note = $("#note-text");
  note.placeholder = pick("Anything to keep in sight", "Lo que quieras tener a la vista");
  if (document.activeElement !== note && !noteTimer && note.value !== state.note) note.value = state.note;

  // The line being edited stays as it is.
  if (editing !== null) return;
  const signature = JSON.stringify([state.tasks, state.done, project, search, language]);
  if (signature === drawnTasks) return;
  drawnTasks = signature;
  const focused = document.activeElement?.dataset?.key;

  drawProjects();
  const pending = state.tasks.filter(isShown);
  const names = {
    late: pick("Late", "Atrasadas"),
    today: pick("Today", "Hoy"),
    upcoming: pick("Coming up", "Próximas"),
    someday: pick("No date", "Sin fecha"),
  };
  const groups = Object.entries(names).flatMap(([group, name]) => {
    const tasks = pending.filter((task) => task.group === group);
    if (tasks.length === 0) return [];
    return h("section", { class: `group ${group}` }, h("h2", {}, name), h("ul", {}, ...tasks.map(row)));
  });
  $("#list").replaceChildren(...(groups.length > 0 ? groups : [h("p", { class: "empty" }, emptyText())]));

  const done = state.done.filter(isShown);
  $("#done").hidden = done.length === 0;
  $("#done summary").textContent = pick(`Done (${done.length})`, `Hechas (${done.length})`);
  $("#done > div").replaceChildren(h("div", { class: "group" }, h("ul", {}, ...done.map(row))));
  if (focused) document.querySelector(`[data-key="${CSS.escape(focused)}"]`)?.focus();
}

function emptyText() {
  if (search || project) {
    return pick("No pending task matches.", "Ninguna tarea pendiente coincide.");
  }
  return pick(
    "Nothing pending. Write above what you have to do, as you would say it.",
    "Nada pendiente. Escribe arriba lo que tengas que hacer, como lo dirías.",
  );
}

const fold = (text) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

function isShown(task) {
  if (project && task.project !== project) return false;
  const text = fold([task.title, task.project ?? "", ...task.tags.map((tag) => `#${tag}`)].join(" "));
  return fold(search).split(/\s+/).every((word) => text.includes(word));
}

function projectNames() {
  const names = state.tasks.map((task) => task.project).filter(Boolean);
  return [...new Set(names)].sort((a, b) => a.localeCompare(b));
}

function drawProjects() {
  const names = projectNames();
  if (project && !names.includes(project)) names.push(project);
  const choice = (name, text) =>
    h(
      "button",
      {
        type: "button",
        class: "choice",
        "aria-pressed": String(project === name),
        "data-key": `project-${name}`,
        onclick: () => {
          project = name;
          drawTasks();
        },
      },
      text,
    );
  $("#filter").hidden = state.tasks.length < 2 && !search && !project;
  $("#projects").replaceChildren(
    ...(names.length > 0 ? [choice(null, pick("All", "Todas")), ...names.map((name) => choice(name, `@${name}`))] : []),
  );
}

function row(task) {
  const isDone = task.group === "done";
  const { id } = task;
  const about = [];
  if (task.repeats) about.push(h("span", {}, task.repeats));
  if (task.project) {
    const only = () => {
      project = task.project;
      drawTasks();
    };
    about.push(h("button", { type: "button", onclick: only }, `@${task.project}`));
  }
  for (const tag of task.tags) {
    const find = () => {
      search = $("#search").value = `#${tag}`;
      drawTasks();
    };
    about.push(h("button", { type: "button", onclick: find }, `#${tag}`));
  }
  const check = h("input", {
    type: "checkbox",
    "data-key": `check-${id}`,
    "aria-label": pick(`Complete ${task.title}`, `Completar ${task.title}`),
    onchange: () =>
      isDone
        ? change("reopen", { id }, pick(`Pending again: ${task.title}`, `Pendiente de nuevo: ${task.title}`))
        : change("done", { id }, pick(`Done: ${task.title}`, `Hecha: ${task.title}`)),
  });
  check.checked = isDone;

  const action = (name, title, onclick) =>
    h("button", { type: "button", title, "aria-label": `${title}: ${task.title}`, "data-key": `${name}-${id}`, onclick }, icon(name));
  const item = h(
    "li",
    { class: isDone ? "task is-done" : "task" },
    isDone
      ? h("span", {})
      : h(
          "button",
          {
            type: "button",
            class: task.when ? "when" : "when none",
            title: pick("Change the date", "Cambiar la fecha"),
            "aria-label": `${pick("Change the date", "Cambiar la fecha")}: ${task.title}`,
            "aria-haspopup": "menu",
            "data-key": `when-${id}`,
            onclick: (event) => openMenu(event.currentTarget, task),
          },
          task.when || icon("calendar"),
        ),
    check,
    h(
      "div",
      { class: "what" },
      h(
        "button",
        {
          type: "button",
          class: "title",
          title: pick("Edit", "Editar"),
          "data-key": `title-${id}`,
          onclick: () => edit(item, task),
        },
        task.priority === "high" && !isDone
          ? h("span", { class: "urgent", role: "img", "aria-label": pick("Urgent", "Urgente") }, "!")
          : "",
        task.title,
      ),
      ...about,
    ),
    h(
      "div",
      { class: "actions" },
      isDone
        ? ""
        : action("focus", pick("Focus on it", "Foco en esta"), () => change("focus", { action: "start", task: task.title })),
      action("delete", pick("Delete", "Borrar"), () =>
        change("delete", { id }, pick(`Deleted: ${task.title}`, `Borrada: ${task.title}`)),
      ),
    ),
  );
  return item;
}

/** Turns the row into the line that would create the task. */
function edit(item, task) {
  editing = task.id;
  const input = h("input", { "aria-label": pick("Edit the task", "Editar la tarea"), autocomplete: "off" });
  input.value = task.line;
  let isOver = false;
  const finish = async (save) => {
    if (isOver) return;
    isOver = true;
    editing = null;
    drawnTasks = "";
    const isNew = input.value.trim() && input.value !== task.line;
    if (save && isNew) {
      const worked = await change("edit", { id: task.id, text: input.value }, pick("Changed", "Cambiada"));
      if (!worked) drawTasks();
    } else {
      drawTasks();
    }
    document.querySelector(`[data-key="title-${task.id}"]`)?.focus();
  };
  input.addEventListener("keydown", (event) => {
    if (event.key === "Escape") finish(false);
  });
  input.addEventListener("blur", () => finish(true));
  const form = h("form", {}, input);
  form.addEventListener("submit", (event) => {
    event.preventDefault();
    finish(true);
  });
  item.querySelector(".what").remove();
  item.querySelector(".actions").remove();
  item.append(form);
  input.focus();
}

// The dates

function openMenu(button, task) {
  const day = (count) => {
    const date = new Date(`${state.today}T12:00:00`);
    date.setDate(date.getDate() + count);
    return date;
  };
  const iso = (date) =>
    [date.getFullYear(), String(date.getMonth() + 1).padStart(2, "0"), String(date.getDate()).padStart(2, "0")].join("-");
  const short = (date) => date.toLocaleDateString(language === "es" ? "es" : "en-GB", { weekday: "short", day: "numeric", month: "short" });
  const menu = $("#menu");
  const move = (due) => {
    menu.hidePopover();
    change("move", { id: task.id, due }, pick(`Date changed: ${task.title}`, `Fecha cambiada: ${task.title}`));
  };
  const toMonday = (8 - day(0).getDay()) % 7 || 7;
  const options = [
    [pick("Today", "Hoy"), day(0)],
    [pick("Tomorrow", "Mañana"), day(1)],
    [pick("Monday", "Lunes"), day(toMonday)],
    [pick("In a week", "En una semana"), day(7)],
  ].filter(([, date], index, all) => all.findIndex(([, other]) => iso(other) === iso(date)) === index);
  const input = h("input", { type: "date", onchange: () => input.value && move(input.value) });
  input.value = task.due ?? "";
  // Typing a date passes through others that are not the one meant.
  let isTyping = false;
  input.addEventListener("keydown", (event) => {
    isTyping = event.key !== "Enter";
    if (event.key === "Enter" && input.value) move(input.value);
  });
  input.onchange = () => !isTyping && input.value && move(input.value);

  menu.replaceChildren(
    ...options.map(([name, date]) =>
      h("button", { type: "button", onclick: () => move(iso(date)) }, name, h("span", {}, short(date))),
    ),
    task.due ? h("button", { type: "button", onclick: () => move(null) }, pick("No date", "Sin fecha")) : "",
    h("label", {}, pick("Another day", "Otro día"), input),
  );
  menu.showPopover();
  button.setAttribute("aria-expanded", "true");
  const box = button.getBoundingClientRect();
  const top = Math.min(box.bottom + 4, innerHeight - menu.offsetHeight - 8);
  menu.style.top = `${Math.max(8, top)}px`;
  menu.style.left = `${Math.min(box.left, innerWidth - menu.offsetWidth - 8)}px`;
  menu.querySelector("button").focus();
  menu.addEventListener(
    "toggle",
    () => {
      button.removeAttribute("aria-expanded");
      if (button.isConnected && menu.contains(document.activeElement)) button.focus();
    },
    { once: true },
  );
}
$("#menu").addEventListener("keydown", (event) => {
  const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
  if (!step || event.target.matches("input")) return;
  event.preventDefault();
  const buttons = [...event.currentTarget.querySelectorAll("button")];
  buttons.at((buttons.indexOf(document.activeElement) + step) % buttons.length).focus();
});

// Adding

$("#add").addEventListener("submit", async (event) => {
  event.preventDefault();
  const input = $("#line");
  if (input.value.trim() && (await add(input.value))) {
    input.value = "";
    drawPreview();
  }
  input.focus();
});

async function add(text) {
  const before = new Set(state.tasks.map((task) => task.id));
  if (!(await change("add", { text, project }))) return false;
  const added = state.tasks.filter((task) => !before.has(task.id));
  const what = added.length === 1 ? added[0].title : pick(`${added.length} tasks`, `${added.length} tareas`);
  toast(pick(`Added: ${what}`, `Añadida: ${what}`), true);
  return true;
}

$("#line").addEventListener("input", () => {
  clearTimeout(previewTimer);
  previewTimer = setTimeout(drawPreview, 120);
});
// A list copied from somewhere else becomes one task for each line.
$("#line").addEventListener("paste", (event) => {
  const text = event.clipboardData.getData("text").trim();
  const lines = text.split(/\r?\n/).map((line) => line.replace(/^\s*(?:[-*•]|\d+[.)]|\[[ x]?\])\s+(?:\[[ x]?\]\s+)?/i, ""));
  if (lines.length > 1) {
    event.preventDefault();
    add(lines.join("\n"));
  }
});
$("#line").addEventListener("keydown", (event) => {
  const first = $("#preview button");
  if (event.key === "Tab" && !event.shiftKey && first) {
    event.preventDefault();
    first.click();
  } else if (event.key === "Escape") {
    event.target.value = "";
    drawPreview();
  }
});

/** The @project or #tag being typed, and the names that start like it. */
function completions(input) {
  const before = input.value.slice(0, input.selectionStart);
  const word = before.split(/\s/).at(-1);
  if (word.length < 2 || !"@#".includes(word[0])) return [];
  const names = word[0] === "@" ? projectNames() : state.tags;
  return names
    .filter((name) => !/\s/.test(name) && fold(name).startsWith(fold(word.slice(1))) && fold(name) !== fold(word.slice(1)))
    .slice(0, 5)
    .map((name) => ({ text: word[0] + name, from: before.length - word.length, to: before.length }));
}

async function drawPreview() {
  const input = $("#line");
  const text = input.value;
  const number = ++previewNumber;
  const box = $("#preview");
  if (!text.trim()) return box.replaceChildren();
  let quick;
  try {
    quick = await ask("parse", { text, project });
  } catch (error) {
    return fail(error);
  }
  // An older answer may arrive after a newer one.
  if (number !== previewNumber) return;
  const parts = [];
  if (quick.when) parts.push(h("b", {}, quick.time ? `${quick.when}, ${quick.time}` : quick.when));
  if (quick.repeats) parts.push(h("span", {}, quick.repeats));
  if (quick.project) parts.push(h("span", {}, `@${quick.project}`));
  for (const tag of quick.tags) parts.push(h("span", {}, `#${tag}`));
  if (quick.priority === "high") parts.push(h("span", {}, pick("urgent", "urgente")));
  if (quick.priority === "low") parts.push(h("span", {}, pick("not urgent", "sin prisa")));
  const names = completions(input);
  if (names.length > 0) {
    parts.push(h("kbd", {}, "Tab"));
    for (const { text: name, from, to } of names) {
      const complete = () => {
        input.setRangeText(`${name} `, from, to, "end");
        input.focus();
        drawPreview();
      };
      parts.push(h("button", { type: "button", onclick: complete }, name));
    }
  }
  box.replaceChildren(...parts);
}

$("#search").addEventListener("input", (event) => {
  search = event.target.value.trim();
  drawTasks();
});

// The note saves itself

function saveNote() {
  clearTimeout(noteTimer);
  noteTimer = undefined;
  const text = $("#note-text").value;
  if (state && text.trimEnd() !== state.note) change("note", { text });
}
$("#note-text").addEventListener("input", () => {
  clearTimeout(noteTimer);
  noteTimer = setTimeout(saveNote, 700);
});
$("#note-text").addEventListener("blur", saveNote);

// Undo and keys

function undo() {
  change("undo", {}, pick("Undone", "Deshecho"));
}

function toast(message, canUndo) {
  clearTimeout(toastTimer);
  const button = h("button", { type: "button", onclick: undo }, pick("Undo", "Deshacer"));
  $("#toast").replaceChildren(h("span", {}, message), canUndo ? button : "");
  toastTimer = setTimeout(() => $("#toast").replaceChildren(), 7000);
}

document.addEventListener("keydown", (event) => {
  if (!state || !key) return;
  const isTyping = event.target.matches("input:not([type=checkbox]), textarea");
  if ((event.ctrlKey || event.metaKey) && !event.shiftKey && event.key.toLowerCase() === "z") {
    // Inside a text it undoes what was typed, as everywhere else.
    if (isTyping && event.target.value) return;
    event.preventDefault();
    undo();
    return;
  }
  if (isTyping || event.ctrlKey || event.metaKey || event.altKey) return;
  const act = {
    n: () => (show("tasks"), $("#line").focus()),
    "/": () => (show("tasks"), $("#search").focus()),
    u: undo,
    1: () => show("tasks"),
    2: () => show("system"),
  }[event.key];
  if (act) {
    event.preventDefault();
    act();
  }
});

// Starting

setLanguage(navigator.language);
tab = sessionStorage.getItem("qtask-tab") === "system" ? "system" : "tasks";
function takeAddress() {
  if (location.hash.length < 2) return "";
  const found = takeKey(location.hash);
  // Out of sight: the address bar shows up in screenshots.
  history.replaceState(null, "", "/");
  return found;
}
addEventListener("hashchange", () => {
  const found = takeAddress();
  if (found) start(found);
});
document.addEventListener("visibilitychange", refresh);
start(takeAddress() || localStorage.getItem(KEY) || "");
setInterval(refresh, PERIOD);
setInterval(() => {
  tickFocus();
  tickSystem();
}, 1000);
if (matchMedia("(hover: hover)").matches && key && tab === "tasks") $("#line").focus();
