// Signing in to each site in turn, in Waterloo's own window.
import { invoke } from "@tauri-apps/api/core";
import type { SiteName } from "./words.ts";

/** What she has to do in the other window. */
export const TODO: Record<SiteName, { todo: string; skip: string }> = {
  LEARN: { todo: "In the other window, sign in with your Waterloo account. Approve it on your phone if it asks.", skip: "Cancel" },
  Outline: { todo: "If the other window asks, sign in the same way.", skip: "Skip Outline" },
  Crowdmark: { todo: "In the other window, press “Sign in with LEARN”.", skip: "Skip Crowdmark" },
  Odyssey: { todo: "If the other window asks, sign in the same way.", skip: "Skip exams and seats" },
};
export const DUO_HINT = "Didn't get a Duo request? Open Duo Mobile on your phone, or choose another way to approve on Waterloo's page.";
export const DUO_HINT_AFTER = 3 * 60 * 1000;

export type Pages = {
  start(site: SiteName): void;
  /** A window is open. Gives what to do once it is closed. */
  waiting(site: SiteName): () => void;
  done(site: SiteName, ok: boolean): void | Promise<unknown>;
};
export const sites = (crowdmark: boolean): SiteName[] => ["LEARN", "Outline", ...(crowdmark ? ["Crowdmark" as const] : []), "Odyssey"];

/** Says false if LEARN's window was closed. The other sites are extra: LEARN
 * is still checked then, and the check says how the others went. */
export async function signInAll(crowdmark: boolean, pages: Pages): Promise<boolean> {
  for (const site of sites(crowdmark)) {
    pages.start(site);
    // An earlier sign-in often still works, and then no window opens.
    let stop = () => {};
    const timer = setTimeout(() => {
      stop = pages.waiting(site);
    }, 1500);
    let ok = false;
    try {
      ok = await invoke<boolean>("sign_in", { site: site.toLowerCase() });
    } catch (error) {
      if (site === "LEARN") throw error;
    } finally {
      clearTimeout(timer);
      stop();
    }
    await pages.done(site, ok);
    if (!ok && site === "LEARN") return false;
  }
  return true;
}
export const showWindow = () => invoke("show_sign_in").catch(() => {});
export const cancelWindow = () => invoke("cancel_sign_in").catch(() => {});
