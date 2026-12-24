import { invoke } from "@tauri-apps/api/core";

const output = document.querySelector<HTMLPreElement>("#output")!;

function button(id: string, command: string, done: (result: unknown) => string) {
  document.querySelector(id)!.addEventListener("click", async () => {
    output.textContent = "Working...";
    try {
      output.textContent = done(await invoke(command));
    } catch (error) {
      output.textContent = `FAILED ${error}`;
    }
  });
}

button("#login", "open_login", () => "Log in in the other window, then press Who am I.");
button("#whoami", "who_am_i", (name) => `Logged in as ${name}`);
