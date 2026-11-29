import { expect } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import App from "../App";
import { FakeBackend } from "./fakeBackend";

/** Renders the whole app against a fresh fake backend. */
export async function renderApp(setup?: (b: FakeBackend) => void) {
  const backend = new FakeBackend();
  setup?.(backend);
  backend.install();
  const user = userEvent.setup();
  render(<App />);
  await waitFor(() => expect(backend.callsTo("items_list").length).toBeGreaterThan(0));
  await screen.findByRole("navigation", { name: "Filter" });
  return { backend, user };
}
