// Takes screenshots of the web page with a headless Chrome.
//
// Usage: node shot.mjs ADDRESS SHOTS.json
// Each shot: { "file", "width", "height", "dark", "scale", "language", "transparent",
//              "steps": [JavaScript, ...], "pause" }
// With "frames", a prefix, each step leaves an image of the page, and what the command in "beside"
// prints at that moment.

import { execSync, spawn } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

const [address, list] = process.argv.slice(2);
const profile = mkdtempSync(join(tmpdir(), "qtask-shot-"));
const chrome = spawn(
  process.env.CHROME ?? "google-chrome-stable",
  [
    "--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--hide-scrollbars",
    "about:blank",
  ],
  { stdio: ["ignore", "ignore", "pipe"] },
);
const endpoint = await new Promise((resolve) => {
  let text = "";
  chrome.stderr.on("data", (part) => {
    text += part;
    const found = text.match(/ws:\/\/127\.0\.0\.1:(\d+)/);
    if (found) resolve(`http://127.0.0.1:${found[1]}`);
  });
});

try {
  for (const shot of JSON.parse(readFileSync(list, "utf8"))) {
    const target = await (await fetch(`${endpoint}/json/new?about:blank`, { method: "PUT" })).json();
    const socket = new WebSocket(target.webSocketDebuggerUrl);
    await new Promise((resolve) => (socket.onopen = resolve));
    let count = 0;
    const waiting = new Map();
    socket.onmessage = ({ data }) => {
      const message = JSON.parse(data);
      if (message.id) waiting.get(message.id)(message.result ?? message.error);
      else if (message.method === "Runtime.exceptionThrown") {
        console.log(shot.file, "EXCEPTION", message.params.exceptionDetails.exception?.description);
      } else if (message.method === "Log.entryAdded") {
        console.log(shot.file, "LOG", message.params.entry.text);
      }
    };
    const send = (method, params = {}) =>
      new Promise((resolve) => {
        waiting.set(++count, resolve);
        socket.send(JSON.stringify({ id: count, method, params }));
      });
    await send("Runtime.enable");
    await send("Log.enable");
    await send("Emulation.setDeviceMetricsOverride", {
      width: shot.width,
      height: shot.height,
      deviceScaleFactor: shot.scale ?? 1,
      mobile: false,
    });
    await send("Emulation.setEmulatedMedia", {
      features: [{ name: "prefers-color-scheme", value: shot.dark ? "dark" : "light" }],
    });
    if (shot.transparent) {
      await send("Emulation.setDefaultBackgroundColorOverride", { color: { r: 0, g: 0, b: 0, a: 0 } });
    }
    await send("Network.setUserAgentOverride", { userAgent: "qtask", acceptLanguage: shot.language ?? "en" });
    await send("Page.bringToFront");
    await send("Page.navigate", { url: shot.address ?? address });
    await sleep(1200);
    for (const [number, step] of (shot.steps ?? []).entries()) {
      const { result, exceptionDetails } = await send("Runtime.evaluate", {
        expression: `(async () => { ${step} })()`,
        awaitPromise: true,
        returnByValue: true,
      });
      if (exceptionDetails) console.log(shot.file, "STEP", exceptionDetails.exception?.description);
      if (result?.value !== undefined) console.log(shot.file, JSON.stringify(result.value));
      await sleep(shot.pause ?? 450);
      if (shot.frames) {
        const name = shot.frames + String(number).padStart(3, "0");
        // Chrome sometimes waits for a change in the page that never comes: make one, and insist.
        let picture;
        while (!picture) {
          await send("Runtime.evaluate", { expression: "document.body.style.outline = `0 solid rgb(${Date.now() % 255} 0 0)`" });
          picture = await Promise.race([send("Page.captureScreenshot", { format: "png" }), sleep(1000)]);
        }
        const { data } = picture;
        writeFileSync(`${name}.png`, Buffer.from(data, "base64"));
        writeFileSync(`${name}.txt`, execSync(shot.beside));
      }
    }
    if (shot.file) {
      const { data } = await send("Page.captureScreenshot", { format: "png", captureBeyondViewport: Boolean(shot.whole) });
      writeFileSync(shot.file, Buffer.from(data, "base64"));
    }
    await send("Page.close");
  }
} finally {
  chrome.kill();
  await new Promise((resolve) => chrome.on("exit", resolve));
  rmSync(profile, { recursive: true, force: true, maxRetries: 5 });
}
