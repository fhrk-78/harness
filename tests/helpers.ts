// Shared helpers for the headless E2E tests: every test opens the desktop
// viewport (the headless default is phone-sized) against a temp folder.
import { exists, rmdir, unlink } from "fs/promises";
import { homedir } from "os";

export const WINDOW = { width: 1280, height: 800, locale: "ja-JP" };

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
