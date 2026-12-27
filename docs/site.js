// Shows the command of the visitor's system, and copies commands.

const windows = /windows/i.test(navigator.userAgent);
const main = document.querySelector(".command code");
if (windows) main.textContent = main.dataset.windows;

for (const button of document.querySelectorAll("button[data-copied]")) {
  const name = button.textContent;
  button.hidden = !navigator.clipboard;
  button.addEventListener("click", async () => {
    await navigator.clipboard.writeText(button.parentElement.querySelector("code").textContent);
    button.textContent = button.dataset.copied;
    setTimeout(() => (button.textContent = name), 2000);
  });
}
