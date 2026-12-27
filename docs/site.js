// Shows the command of the visitor's system, and copies commands.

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
