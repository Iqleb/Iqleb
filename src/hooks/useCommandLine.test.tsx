import { act, renderHook, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { ConvertRequest } from "../commandLine";
import { COMMAND_PLAN_OUTPUT } from "../ipc.generated";
import { setPlatform } from "../platform";
import { useCommandLine } from "./useCommandLine";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

const request: ConvertRequest = { command: "convert_file", formats: ["csv"], args: { input: "/data/orders.csv", to: "parquet" } };

afterEach(() => invoke.mockReset());

describe("useCommandLine", () => {
  it("asks plan_output for the plan and spells the command for it", async () => {
    setPlatform("linux");
    invoke.mockResolvedValue([{ path: "/data/orders.parquet", replaces: true, renamed: false }]);
    const { result } = renderHook(() => useCommandLine(request));
    await waitFor(() => expect(result.current.line).not.toBeNull());
    expect(invoke).toHaveBeenCalledWith(COMMAND_PLAN_OUTPUT, { inputs: ["/data/orders.csv"], to: "parquet", mode: "files", saving: undefined });
    const text = "iqleb convert /data/orders.csv --to parquet -o /data/orders.parquet --overwrite";
    expect(result.current.line).toEqual({ text });
    expect(result.current.textFor({ ...request })).toBe(text);
    expect(result.current.textFor({ ...request, args: { ...request.args, to: "json" } })).toBeNull();
  });

  it("takes the command away as soon as the target or a setting changes, and shows the new one once its file name is known", async () => {
    setPlatform("linux");
    let answer = (_: { path: string; replaces: boolean; renamed: boolean }[]) => {};
    invoke.mockImplementation(() => new Promise((resolve) => (answer = resolve)));
    const { result, rerender } = renderHook(({ sent }) => useCommandLine(sent), { initialProps: { sent: request } });
    const planned = async (path: string) => {
      await act(async () => {});
      await act(async () => answer([{ path, replaces: false, renamed: false }]));
      return result.current.line?.text;
    };
    expect(await planned("/data/orders.parquet")).toBe("iqleb convert /data/orders.csv --to parquet -o /data/orders.parquet");
    const json: ConvertRequest = { ...request, args: { ...request.args, to: "json" } };
    rerender({ sent: json });
    expect(result.current.line).toBeNull();
    expect(await planned("/data/orders.json")).toBe("iqleb convert /data/orders.csv --to json -o /data/orders.json");
    rerender({ sent: { ...json, args: { ...json.args, extras: { failOnLoss: true } } } });
    expect(result.current.line).toBeNull();
    expect(await planned("/data/orders.json")).toBe("iqleb convert /data/orders.csv --to json -o /data/orders.json --fail-on-loss");
  });

  it("asks again for the name when the same conversion comes back, because the first run has taken it", async () => {
    setPlatform("linux");
    invoke.mockResolvedValue([{ path: "/data/orders.parquet", replaces: false, renamed: false }]);
    const { result, rerender } = renderHook(({ sent }: { sent: ConvertRequest | null }) => useCommandLine(sent), { initialProps: { sent: request as ConvertRequest | null } });
    await waitFor(() => expect(result.current.line).not.toBeNull());
    rerender({ sent: null });
    invoke.mockResolvedValue([{ path: "/data/orders (1).parquet", replaces: false, renamed: true }]);
    rerender({ sent: request });
    expect(result.current.textFor(request)).toBeNull();
    await waitFor(() => expect(result.current.line?.text).toContain("orders (1).parquet"));
  });

  it("has no command without a plan and asks nothing", async () => {
    const { result } = renderHook(() => useCommandLine(null));
    await act(async () => {});
    expect(result.current.line).toBeNull();
    expect(invoke).not.toHaveBeenCalled();
  });
});
