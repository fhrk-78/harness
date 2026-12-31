// Shared helpers for the headless E2E tests: every test opens the desktop
// viewport (the headless default is phone-sized) against a temp folder.
import { exists, rmdir, unlink } from "fs/promises";
import { homedir } from "os";

/** Desktop viewport, Japanese locale (the headless default is phone-sized). */
export const WINDOW = { width: 1280, height: 800, locale: "ja-JP" };

/**
 * The onboarding entry stored in the app's key-value storage after the
 * first-launch onboarding screen is finished. Passing it as `storage` makes
 * a test start on the main screen instead of the onboarding screen.
 */
export const ONBOARDING_DONE = JSON.stringify({
  schema_version: 1,
  theme_mode: "system",
  send_key: "enter",
  notify_response: false,
});

/** A start on the main screen: the desktop viewport with onboarding done. */
export const WINDOW_READY = {
  ...WINDOW,
  storage: { onboarding: ONBOARDING_DONE },
};

export function makeWorkspace(name: string): string {
  const home = homedir().replace(/\\/g, "/");
  return `${home}/AppData/Local/Temp/harness-e2e-${name}-${Date.now()}-${Math.floor(Math.random() * 1_000_000)}`;
}

export async function removeWorkspace(dir: string): Promise<void> {
  for (const name of ["hello.txt", "notes.txt", "other.txt", "export.md"]) {
    try {
      if (await exists(`${dir}/${name}`)) {
        await unlink(`${dir}/${name}`);
      }
    } catch {
      // Nothing to clean up.
    }
  }
  try {
    await rmdir(dir);
  } catch {
    // Nothing to clean up.
  }
}
