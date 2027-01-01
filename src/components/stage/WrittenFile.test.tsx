import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn(() => Promise.resolve()));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { WrittenFile } from "./WrittenFile";

afterEach(cleanup);

it.each([/^Open/, /^Show in folder/])("does nothing on the second click of a double click on %s, which can meet the row of another file", (name) => {
  render(<WrittenFile path="/d/a.parquet" nameId="a" onError={() => {}} />);
  const button = screen.getByRole("button", { name });
  invoke.mockClear();
  for (const detail of [1, 2]) fireEvent.click(button, { detail });
  expect(invoke).toHaveBeenCalledOnce();
  fireEvent.click(button, { detail: 0 });
  expect(invoke).toHaveBeenCalledTimes(2);
});
