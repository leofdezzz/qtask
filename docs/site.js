// Shows the command of the visitor's system, copies commands, and stops the film.

const windows = /windows/i.test(navigator.userAgent);
const main = document.querySelector(".command code");
if (windows) main.textContent = main.dataset.windows;

for (const button of document.querySelectorAll("button[data-copied]")) {
  const name = button.textContent;
  button.hidden = !navigator.clipboard;
  button.addEventListener("click", async () => {
    const code = button.parentElement.querySelector("code");
    try {
      await navigator.clipboard.writeText(code.textContent);
    } catch {
      getSelection().selectAllChildren(code); // Ready to be copied by hand.
      return;
    }
    button.textContent = button.dataset.copied;
    setTimeout(() => (button.textContent = name), 2000);
  });
}

const film = document.querySelector(".film video");
const stop = document.querySelector(".film button");
const pause = stop.textContent;
const name = () => (stop.textContent = film.paused ? stop.dataset.play : pause);
film.addEventListener("play", name);
film.addEventListener("pause", name);
stop.addEventListener("click", () => (film.paused ? film.play() : film.pause()));
if (matchMedia("(prefers-reduced-motion: reduce)").matches) {
  film.autoplay = false;
  film.pause();
}
name();
