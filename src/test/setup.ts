import "@testing-library/jest-dom/vitest";
import { cleanup } from "@testing-library/react";
import { clearMocks } from "@tauri-apps/api/mocks";
import { afterEach } from "vitest";

afterEach(async () => {
  cleanup();
  // Let effect cleanups (e.g. async event unlisten) finish before the IPC mocks go away.
  await new Promise((r) => setTimeout(r, 0));
  clearMocks();
});
