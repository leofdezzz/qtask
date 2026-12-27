// How each machine is doing: a sentence, the charts of the last hour and the details.

import { h, language, pick, svg } from "/dom.js";

const PERIOD = 2;
const MAX_POINTS = 1800;
/** Minutes that the charts can show. */
const RANGES = [5, 15, 60];
/** Without a measurement for this long, the line breaks. */
const GAP = 15;

// Positions in each point of the history.
const [AT, CPU, MEMORY, GPU, TEMPERATURE, DOWN, UP, READ, WRITTEN] = [0, 1, 2, 3, 4, 5, 6, 7, 8];

/** Name of the machine to its points. */
const histories = new Map();
let selected = null;
let minutes = 5;
let byMemory = false;
let isTableOpen = false;
let charts = [];
/** Where the pointer is, shared by all the charts to compare the same moment. */
let cursor = null;
let page = null;
let last = null;

const idOf = (machine) => `${machine.local}/${machine.snapshot.name}`;

export function system(root, state, ask, key) {
  last = { root, state, ask, key };
  const machine =
    state.machines.find((other) => idOf(other) === selected) ??
    // The interesting one is the one that is not showing this.
    state.machines.find((other) => !other.local) ??
    state.machines[0];
  if (!machine) {
    root.replaceChildren(h("p", { class: "about" }, pick("Measuring…", "Midiendo…")));
    return;
  }
  for (const other of state.machines) follow(other, ask, other === machine);

  const signature = [idOf(machine), state.machines.map(idOf), minutes, language, machine.snapshot.gpus.length].join();
  if (page?.signature !== signature || !root.contains(page.top)) {
    page = build(root, machine, key);
    page.signature = signature;
  }
  update(machine);
}

/** For the hover of the charts to keep up between states. */
export function tick() {
  if (last && !last.root.hidden && cursor !== null) charts.forEach((chart) => chart.point());
}

/** Loads the history once and then adds what each state brings. */
function follow(machine, ask, isShown) {
  const id = idOf(machine);
  const history = histories.get(id);
  const { snapshot, at } = machine;
  if (history?.points && at - (history.points.at(-1)?.[AT] ?? 0) < GAP * 2) {
    if (at > (history.points.at(-1)?.[AT] ?? 0)) {
      const gpus = snapshot.gpus.map((gpu) => gpu.percent);
      history.points.push([
        at,
        snapshot.cpu,
        percent(snapshot.memory),
        gpus.length > 0 ? Math.max(...gpus) : null,
        snapshot.temperature,
        snapshot.down,
        snapshot.up,
        snapshot.read,
        snapshot.written,
      ]);
      if (history.points.length > MAX_POINTS) history.points.shift();
    }
  } else if (isShown && !history?.isLoading) {
    histories.set(id, { isLoading: true });
    ask("history", { name: snapshot.name, local: machine.local })
      .then((points) => {
        histories.set(id, { points: points ?? [] });
        charts.forEach((chart) => chart.draw());
      })
      .catch(() => histories.delete(id));
  }
}

// Figures

const percent = ({ used, total }) => (total > 0 ? (used / total) * 100 : 0);
const whole = (value) => value.toLocaleString(language, { maximumFractionDigits: 0 });
const asPercent = (value) => `${whole(value)} %`;
const asDegrees = (value) => `${whole(value)} °C`;
const asSpeed = (value) => `${bytes(value)}/s`;

function bytes(amount) {
  const units = ["B", "KB", "MB", "GB", "TB"];
  let unit = 0;
  while (amount >= 999.5 && unit < units.length - 1) {
    amount /= 1024;
    unit += 1;
  }
  const digits = unit >= 2 && amount < 9.95 ? 1 : 0;
  const text = amount.toLocaleString(language, { minimumFractionDigits: digits, maximumFractionDigits: digits });
  return `${text} ${units[unit]}`;
}

function uptime(seconds) {
  const [days, hours, mins] = [seconds / 86400, seconds / 3600, seconds / 60].map(Math.floor);
  if (days > 1) return pick(`${days} days`, `${days} días`);
  if (hours > 1) return pick(`${hours} hours`, `${hours} horas`);
  return pick(`${mins} minutes`, `${mins} minutos`);
}

// The page

function build(root, machine, key) {
  charts = [];
  const parts = { top: h("div", { class: "toolbar" }) };
  const { machines } = last.state;
  const again = () => {
    page = null;
    system(last.root, last.state, last.ask, last.key);
  };
  const choice = (text, isOn, choose) =>
    h(
      "button",
      {
        type: "button",
        class: "choice",
        "aria-pressed": String(isOn),
        onclick: () => {
          choose();
          again();
        },
      },
      text,
    );
  parts.top.append(
    h(
      "div",
      {},
      ...(machines.length > 1
        ? machines.map((other) =>
            choice(other.snapshot.name, other === machine, () => {
              selected = idOf(other);
            }),
          )
        : [h("span", { class: "choice" }, machine.snapshot.name)]),
    ),
    h(
      "div",
      {},
      ...RANGES.map((range) =>
        choice(range === 60 ? pick("1 hour", "1 hora") : `${range} min`, range === minutes, () => {
          minutes = range;
        }),
      ),
    ),
  );
  parts.verdict = h("h1");
  parts.about = h("p", { class: "about" });

  const panel = (title, ...children) => {
    const figure = h("div", { class: "figure" });
    return { box: h("section", { class: "panel" }, h("h2", {}, title), figure, ...children), figure };
  };
  const plotted = (title, options) => {
    const plot = chart(title, options, () => histories.get(idOf(currentMachine()))?.points ?? []);
    charts.push(plot);
    return panel(title, plot.box);
  };
  const share = { max: () => 100, format: asPercent };
  parts.cores = h("div", { class: "cores" });
  parts.cpu = plotted(pick("Processor", "Procesador"), { ...share, series: [{ at: CPU, name: "CPU" }] });
  parts.cpu.box.append(parts.cores);
  parts.memory = plotted(pick("Memory", "Memoria"), {
    ...share,
    series: [{ at: MEMORY, name: pick("Memory", "Memoria") }],
  });
  if (machine.snapshot.gpus.length > 0) {
    const name = machine.snapshot.gpus.map((gpu) => gpu.name).join(", ");
    parts.gpu = plotted(name, { ...share, series: [{ at: GPU, name: "GPU" }] });
  }
  if (machine.snapshot.temperature !== null) {
    parts.temperature = plotted(pick("Processor temperature", "Temperatura del procesador"), {
      max: () => 100,
      format: asDegrees,
      series: [{ at: TEMPERATURE, name: pick("Temperature", "Temperatura") }],
    });
  }
  // Below this, the smallest traffic would fill the chart.
  const flow = { max: (peak) => nice(Math.max(peak, 100 * 1024)), format: asSpeed };
  parts.network = plotted(pick("Network", "Red"), {
    ...flow,
    series: [
      { at: DOWN, name: pick("Down", "Bajada") },
      { at: UP, name: pick("Up", "Subida") },
    ],
  });
  parts.disk = plotted(pick("Disk activity", "Actividad del disco"), {
    ...flow,
    series: [
      { at: READ, name: pick("Read", "Lectura") },
      { at: WRITTEN, name: pick("Write", "Escritura") },
    ],
  });

  parts.processes = h("tbody");
  const sorter = (text, isMemory) => {
    const button = h("button", { type: "button", onclick: () => ((byMemory = isMemory), update(currentMachine())) }, text);
    return h("th", { scope: "col" }, button);
  };
  parts.sorters = [sorter("CPU", false), sorter(pick("Memory", "Memoria"), true)];
  const processes = h(
    "section",
    { class: "panel" },
    h("h2", {}, pick("Processes", "Procesos")),
    h(
      "div",
      { class: "scroll" },
      h(
        "table",
        {},
        h("thead", {}, h("tr", {}, h("th", { scope: "col" }, pick("Name", "Nombre")), ...parts.sorters)),
        parts.processes,
      ),
    ),
  );
  parts.meters = h("div", { class: "meters" });
  parts.warnings = h("div");
  const space = h("section", { class: "panel" }, h("h2", {}, pick("Disk space", "Espacio en disco")), parts.meters);
  const warnings = h("section", { class: "panel" }, h("h2", {}, pick("Warnings", "Avisos")), parts.warnings);

  parts.table = h("div", { class: "scroll" });
  const table = h("details", {}, h("summary", {}, pick("See the figures in a table", "Ver las cifras en una tabla")), parts.table);
  table.open = isTableOpen;
  table.addEventListener("toggle", () => {
    isTableOpen = table.open;
    update(currentMachine());
  });

  const plots = [parts.cpu, parts.memory, parts.gpu, parts.temperature, parts.network, parts.disk];
  const boxes = plots.filter(Boolean).map((part) => part.box);
  if (boxes.length % 2 === 1) boxes[0].classList.add("whole");
  root.replaceChildren(
    parts.top,
    parts.verdict,
    parts.about,
    h("div", { class: "panels" }, ...boxes, processes, h("div", { class: "stack" }, space, warnings)),
    table,
    ...connect(key),
  );
  return parts;
}

function currentMachine() {
  const { machines } = last.state;
  const [id] = page ? [page.id] : [selected];
  return machines.find((machine) => idOf(machine) === id) ?? machines.find((machine) => !machine.local) ?? machines[0];
}

function update(machine) {
  const { snapshot } = machine;
  const parts = page;
  parts.id = idOf(machine);
  const wrong = machine.silent || machine.episodes.some((episode) => !episode.ended);
  parts.verdict.textContent = machine.summary;
  parts.verdict.className = wrong ? "wrong" : "";
  const about = [snapshot.os, snapshot.processor, `${pick("on for", "encendido hace")} ${uptime(snapshot.uptime)}`];
  parts.about.textContent = about.filter(Boolean).join(", ");

  const strong = (text, kind = "") => h("strong", { class: kind }, text);
  const cpu = [strong(asPercent(snapshot.cpu))];
  if (snapshot.frequency > 0) {
    const ghz = (snapshot.frequency / 1000).toLocaleString(language, { minimumFractionDigits: 1, maximumFractionDigits: 1 });
    cpu.push(h("span", {}, `${ghz} GHz`));
  }
  cpu.push(h("span", {}, pick(`${snapshot.cores.length} threads`, `${snapshot.cores.length} hilos`)));
  parts.cpu.figure.replaceChildren(...cpu);
  parts.cores.replaceChildren(
    ...snapshot.cores.map((load, index) => {
      const bar = h("i");
      bar.style.height = `${load}%`;
      return h("span", { title: `${pick("Thread", "Hilo")} ${index}: ${asPercent(load)}` }, bar);
    }),
  );

  const { memory, swap } = snapshot;
  const of = pick("of", "de");
  parts.memory.figure.replaceChildren(
    strong(asPercent(percent(memory))),
    h("span", {}, `${bytes(memory.used)} ${of} ${bytes(memory.total)}`),
    swap.used > 0 ? h("span", {}, `swap ${bytes(swap.used)}`) : "",
  );
  if (parts.gpu) {
    parts.gpu.figure.replaceChildren(
      ...snapshot.gpus.flatMap((gpu) => [
        strong(asPercent(gpu.percent)),
        gpu.memory.total > 0 ? h("span", {}, `${bytes(gpu.memory.used)} ${of} ${bytes(gpu.memory.total)}`) : "",
        gpu.temperature !== null ? h("span", {}, asDegrees(gpu.temperature)) : "",
        gpu.power !== null ? h("span", {}, `${whole(gpu.power)} W`) : "",
      ]),
    );
  }
  if (parts.temperature && snapshot.temperature !== null) {
    parts.temperature.figure.replaceChildren(strong(asDegrees(snapshot.temperature)));
  }
  // The legend carries the current value, so a chart is never read by color alone.
  const legend = (name, value, kind) => [h("i", { class: kind }), h("span", {}, name), strong(asSpeed(value), "small")];
  parts.network.figure.replaceChildren(
    ...legend(pick("Down", "Bajada"), snapshot.down, "first"),
    ...legend(pick("Up", "Subida"), snapshot.up, "second"),
  );
  parts.disk.figure.replaceChildren(
    ...legend(pick("Read", "Lectura"), snapshot.read, "first"),
    ...legend(pick("Write", "Escritura"), snapshot.written, "second"),
  );

  parts.sorters.forEach((sorter, index) => {
    if (byMemory === (index === 1)) sorter.setAttribute("aria-sort", "descending");
    else sorter.removeAttribute("aria-sort");
  });
  const top = [...snapshot.processes].sort((a, b) => (byMemory ? b.memory - a.memory : b.cpu - a.cpu || b.memory - a.memory));
  parts.processes.replaceChildren(
    ...top.slice(0, 10).map((process) => {
      const name = process.count > 1 ? `${process.name} (${process.count})` : process.name;
      const cpuText = process.cpu > 0 && process.cpu < 0.5 ? "< 1 %" : asPercent(process.cpu);
      return h("tr", {}, h("td", { title: name }, name), h("td", {}, cpuText), h("td", {}, bytes(process.memory)));
    }),
  );
  parts.meters.replaceChildren(
    ...snapshot.disks.map(({ mount, space }) => {
      const bar = h("i");
      bar.style.width = `${percent(space)}%`;
      const free = `${bytes(Math.max(0, space.total - space.used))} ${pick("free of", "libres de")} ${bytes(space.total)}`;
      return h("section", {}, h("div", {}, h("span", { title: mount }, mount), h("span", {}, free)), h("p", { class: "meter" }, bar));
    }),
  );
  parts.warnings.replaceChildren(
    machine.episodes.length === 0
      ? h("p", { class: "none" }, pick("None so far.", "Ninguno por ahora."))
      : h("ul", { class: "warnings" }, ...machine.episodes.map(warning)),
  );
  charts.forEach((plot) => plot.draw());
  if (isTableOpen) drawTable();
}

function warning({ title, detail, started, ended }) {
  const when = ended ? pick(`${started} to ${ended}`, `de ${started} a ${ended}`) : pick(`since ${started}`, `desde las ${started}`);
  return h("li", {}, h("span", ended ? {} : { class: "now" }, title), h("span", {}, detail), h("time", {}, when));
}

/** A dozen rows of the same range as the charts. */
function drawTable() {
  const points = visible(histories.get(page.id)?.points ?? []);
  const step = Math.max(1, Math.ceil(points.length / 12));
  const rows = points.filter((_, index) => (points.length - 1 - index) % step === 0).reverse();
  const columns = [
    ["CPU", CPU, asPercent],
    [pick("Memory", "Memoria"), MEMORY, asPercent],
    ["GPU", GPU, asPercent],
    [pick("Temperature", "Temperatura"), TEMPERATURE, asDegrees],
    [pick("Down", "Bajada"), DOWN, asSpeed],
    [pick("Up", "Subida"), UP, asSpeed],
    [pick("Read", "Lectura"), READ, asSpeed],
    [pick("Write", "Escritura"), WRITTEN, asSpeed],
  ].filter(([, at]) => rows.some((row) => row[at] !== null));
  const heads = [pick("Time", "Hora"), ...columns.map(([name]) => name)].map((name) => h("th", { scope: "col" }, name));
  const body = rows.map((row) =>
    h("tr", {}, h("td", {}, timeOf(row[AT])), ...columns.map(([, at, format]) => h("td", {}, row[at] === null ? "" : format(row[at])))),
  );
  page.table.replaceChildren(h("table", {}, h("thead", {}, h("tr", {}, ...heads)), h("tbody", {}, ...body)));
}

const timeOf = (at) => new Date(at * 1000).toLocaleTimeString(language, { hour: "2-digit", minute: "2-digit", second: "2-digit", hour12: false });

/** How to see the machine of this browser here. Only when this page comes from another one. */
function connect(key) {
  const isHere = ["localhost", "127.0.0.1"].includes(location.hostname);
  if (isHere || last.state.machines.some((machine) => !machine.local)) return [];
  const command = `qtask connect "${location.origin}/#${key}" --install`;
  const code = h("code", {}, command);
  const button = h("button", { type: "button", class: "quiet" }, pick("Copy", "Copiar"));
  button.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(command);
    } catch {
      // Without HTTPS there is no clipboard: selecting it is what can be done.
      getSelection().selectAllChildren(code);
      document.execCommand("copy");
    }
    button.textContent = pick("Copied", "Copiado");
  });
  const text = pick("To see here how this computer is doing, install qtask in it and run:", "Para ver aquí cómo va este ordenador, instala qtask en él y ejecuta:");
  return [h("section", { class: "connect" }, h("p", {}, text), h("div", { class: "command" }, code, button))];
}

// Charts

const visible = (points) => {
  const start = (points.at(-1)?.[AT] ?? 0) - minutes * 60;
  return points.filter((point) => point[AT] >= start);
};

/** A round number above the peak, in steps that are also round in bytes. */
function nice(peak) {
  let unit = 1;
  while (peak >= unit * 1024) unit *= 1024;
  const step = [1, 2, 5, 10, 20, 50, 100, 200, 500, 1000].find((value) => value * unit >= peak);
  return (step ?? 1024) * unit;
}

function chart(title, { series, max, format }, read) {
  const plot = svg("svg", { role: "img", tabindex: "0", "aria-label": title });
  const tip = h("div", { class: "tip", hidden: "" });
  const box = h("div", { class: "chart" }, plot, tip);
  const kinds = ["first", "second"];
  const [TOP, BOTTOM] = [6, 22];
  let buckets = [];
  let scale = null;
  let isHere = false;

  /** Joins the measurements that fall in the same two pixels. */
  function join(points, end, width) {
    const span = minutes * 60;
    const count = Math.max(1, Math.min(Math.floor(width / 2), Math.floor(span / PERIOD)));
    const slots = new Map();
    for (const point of points) {
      const slot = Math.floor(((point[AT] - (end - span)) / span) * count);
      if (!slots.has(slot)) slots.set(slot, []);
      slots.get(slot).push(point);
    }
    return [...slots.entries()].sort(([a], [b]) => a - b).map(([, group]) => ({
      at: group.at(-1)[AT],
      values: series.map(({ at }) => {
        const values = group.map((point) => point[at]).filter((value) => value !== null);
        return values.length > 0 ? values.reduce((sum, value) => sum + value, 0) / values.length : null;
      }),
    }));
  }

  function draw() {
    const { width, height } = plot.getBoundingClientRect();
    if (width === 0) return;
    const points = visible(read());
    const end = points.at(-1)?.[AT] ?? Date.now() / 1000;
    buckets = join(points, end, width);
    const top = max(Math.max(0, ...buckets.flatMap(({ values }) => values)));
    const x = (at) => width - ((end - at) / (minutes * 60)) * width;
    const y = (value) => TOP + (1 - Math.min(value, top) / top) * (height - TOP - BOTTOM);
    scale = { x, y, width, height };

    const parts = [0, 0.5, 1].map((part) =>
      svg("line", { class: "grid", x1: 0, x2: width, y1: y(top * part), y2: y(top * part) }),
    );
    const label = (text, at, bottom, anchor) => svg("text", { x: at, y: bottom, "text-anchor": anchor }, text);
    const gap = Math.max(GAP, ((minutes * 60) / buckets.length) * 3);
    series.forEach((_, index) => {
      // One stretch for each time without interruptions.
      const stretches = [[]];
      let previous = null;
      for (const { at, values } of buckets) {
        if (values[index] === null || (previous !== null && at - previous > gap)) stretches.push([]);
        if (values[index] !== null) stretches.at(-1).push([x(at), y(values[index])]);
        previous = at;
      }
      for (const stretch of stretches.filter((points) => points.length > 0)) {
        const path = stretch.map(([left, up]) => `${left.toFixed(1)} ${up.toFixed(1)}`).join("L");
        if (series.length === 1) {
          const floor = y(0);
          parts.push(svg("path", { class: "area", d: `M${stretch[0][0]} ${floor}L${path}L${stretch.at(-1)[0]} ${floor}Z` }));
        }
        parts.push(svg("path", { class: `line ${kinds[index]}`, d: `M${path}` }));
      }
    });
    const ago = minutes === 60 ? pick("1 hour ago", "hace 1 hora") : pick(`${minutes} min ago`, `hace ${minutes} min`);
    parts.push(
      label(format(top), 0, y(top) + 15, "start"),
      label(ago, 0, height - 4, "start"),
      label(pick("now", "ahora"), width, height - 4, "end"),
      svg("g", { class: "hover" }),
    );
    plot.replaceChildren(...parts);
    point();
  }

  /** The line at the shared moment, and the figures in the chart under the pointer. */
  function point() {
    const layer = plot.querySelector(".hover");
    if (!layer) return;
    const found = cursor === null ? null : buckets.reduce(
      (best, bucket) => (!best || Math.abs(bucket.at - cursor) < Math.abs(best.at - cursor) ? bucket : best),
      null,
    );
    tip.hidden = !found || !isHere;
    if (!found) return layer.replaceChildren();
    const { x, y, width, height } = scale;
    const left = x(found.at);
    layer.replaceChildren(
      svg("line", { class: "cross", x1: left, x2: left, y1: TOP, y2: height - BOTTOM }),
      ...found.values.flatMap((value, index) =>
        value === null ? [] : [svg("circle", { class: `dot ${kinds[index]}`, cx: left, cy: y(value), r: 4 })],
      ),
    );
    if (!isHere) return;
    tip.replaceChildren(
      timeOf(found.at),
      ...series.map(({ name }, index) =>
        h("div", {}, h("i", { class: kinds[index] }), name, h("b", {}, found.values[index] === null ? "" : format(found.values[index]))),
      ),
    );
    const room = tip.offsetWidth + 12;
    tip.style.left = `${left + room > width ? Math.max(0, left - room) : left + 12}px`;
  }

  function move(at) {
    cursor = at;
    charts.forEach((other) => other.point());
  }
  const leave = () => {
    isHere = false;
    move(null);
  };
  plot.addEventListener("pointermove", (event) => {
    if (buckets.length === 0) return;
    isHere = true;
    const { left, width } = plot.getBoundingClientRect();
    move(buckets.at(-1).at - (1 - (event.clientX - left) / width) * minutes * 60);
  });
  plot.addEventListener("pointerleave", leave);
  plot.addEventListener("blur", leave);
  plot.addEventListener("keydown", (event) => {
    const step = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
    if (!step || buckets.length === 0) return;
    event.preventDefault();
    isHere = true;
    const now = cursor === null ? buckets.length : buckets.findIndex(({ at }) => at >= cursor);
    const next = Math.min(buckets.length - 1, Math.max(0, (now < 0 ? buckets.length - 1 : now) + step));
    move(buckets[next].at);
  });
  new ResizeObserver(draw).observe(box);
  return { box, draw, point };
}
