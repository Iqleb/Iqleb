import { describe, expect, it } from "vitest";
import { cutPath, folderOf, sharedFolder } from "./paths";

describe("output paths", () => {
  it("finds the folder of a Windows and a Linux path", () => {
    expect(folderOf("C:\\Users\\a\\Documents\\orders.parquet")).toBe("C:\\Users\\a\\Documents");
    expect(folderOf("/home/a/Documents/orders.parquet")).toBe("/home/a/Documents");
    expect(folderOf("/orders.parquet")).toBe("/");
  });

  it.each([
    ["one result", ["C:\\out\\a.xlsx"], "C:\\out"],
    ["results in a folder and below it", ["C:\\out\\in\\a.xlsx", "C:\\out\\b.xlsx"], "C:\\out"],
    ["results in two folders side by side", ["/out/in/a.xlsx", "/out/in2/b.xlsx"], "/out"],
    ["results at the top of a disk", ["/in/b.xlsx", "/a.xlsx"], "/"],
    ["results on two disks", ["C:\\out\\a.xlsx", "D:\\b.xlsx"], "C:\\out"],
    ["results on a disk and in the network", ["C:\\out\\a.xlsx", "\\\\nas\\data\\b.xlsx"], "C:\\out"],
    ["results on two servers", ["\\\\nas1\\data\\a.xlsx", "\\\\nas2\\data\\b.xlsx"], "\\\\nas1\\data"],
  ])("finds the folder that holds %s", (_, outputs, folder) => {
    expect(sharedFolder(outputs)).toBe(folder);
  });

  it("shows a path that fits as it is on disk, home included", () => {
    expect(cutPath("/home/a/Documents")).toBe("/home/a/Documents");
    expect(cutPath("C:\\Users\\a\\Documents")).toBe("C:\\Users\\a\\Documents");
  });

  it("cuts a long path from the start, at a folder", () => {
    expect(cutPath("/home/someone/Documents/Projects/2026/Quarterly/Scans", 24)).toBe("…/2026/Quarterly/Scans");
    expect(cutPath("C:\\Users\\someone\\Documents\\Projects\\2026\\Scans", 16)).toBe("…\\2026\\Scans");
  });

  it("shows a direction mark in a folder name instead of letting it turn the text", () => {
    expect(cutPath(`/home/a/${String.fromCharCode(0x202e)}scans`)).toBe("/home/a/<U+202E>scans");
  });

  it("puts no folder before a long name that has none", () => {
    expect(cutPath("quarterly-figures-of-every-branch.csv", 16)).toBe("quarterly-figures-of-every-branch.csv");
  });

  it("keeps the last folder whole even when it alone is too long", () => {
    expect(cutPath("/home/a/a-very-long-folder-name", 10)).toBe("…/a-very-long-folder-name");
  });
});
