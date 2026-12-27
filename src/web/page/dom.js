// Small tools shared by the parts of the page.

export let language = "en";

export function setLanguage(name) {
  language = name?.toLowerCase().startsWith("es") ? "es" : "en";
}

/** The text in the current language. */
export const pick = (en, es) => (language === "es" ? es : en);

export const $ = (selector) => document.querySelector(selector);

/** Creates an element. Texts are always texts, never HTML. */
export function h(name, attributes = {}, ...children) {
  return fill(document.createElement(name), attributes, children);
}

export function svg(name, attributes = {}, ...children) {
  return fill(document.createElementNS("http://www.w3.org/2000/svg", name), attributes, children);
}

function fill(element, attributes, children) {
  for (const [name, value] of Object.entries(attributes)) {
    if (name.startsWith("on")) element.addEventListener(name.slice(2), value);
    else if (value !== undefined) element.setAttribute(name, value);
  }
  element.append(...children.filter((child) => child !== ""));
  return element;
}

const ICONS = {
  calendar: ["M5 6.5h14V19H5Z", "M5 10.5h14", "M9 4.5v3", "M15 4.5v3"],
  focus: ["M12 5v7l4 2.5", "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18Z"],
  delete: ["M5 7h14", "M10 7V4.5h4V7", "m7 7 .8 12.5h8.4L17 7"],
};

export function icon(name) {
  const paths = ICONS[name].map((d) => svg("path", { d }));
  return svg("svg", { class: "icon", viewBox: "0 0 24 24", "aria-hidden": "true" }, ...paths);
}
