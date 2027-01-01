export const BUILD_COMMAND =
  "pnpm build && cargo build --release --locked -p iqleb -p iqleb-cli --features iqleb/custom-protocol";

const TRANSPORTS = { cdp: "win32", webdriver: "linux" };

const INSTALL_KINDS = ["windows-installer", "windows-zip", "microsoft-store", "deb", "other"];

export const USAGE = `usage: node scripts/e2e/run.mjs --exe <app> [--cli <iqleb>] [--transport cdp|webdriver] [--shots <dir>] [--only <scenario>]

Starts the built desktop app and drives its window: on Windows the WebView2
window over the Chrome DevTools Protocol (--transport cdp, the default there),
on Linux the WebKitGTK window over W3C WebDriver through WebKitWebDriver
(--transport webdriver, the default there). It never builds; build the shipped
exe first with:
  ${BUILD_COMMAND}
On Linux, install the .deb and run node scripts/linux/e2e-deb.mjs instead.
--cli defaults to iqleb.exe (Windows) or iqleb (Linux) beside --exe.
--install-kind makes the launch scenario require that app_info installKind,
and cliInstalled for windows-installer, microsoft-store and deb.`;

const VALUED = ["--exe", "--cli", "--shots", "--only", "--transport", "--install-kind"];

export function parseArgs(argv, scenarios, platform = process.platform) {
  const options = { exe: null, cli: null, shots: null, only: null, transport: null, installKind: null, help: false };
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (arg === "--help" || arg === "-h") {
      options.help = true;
      continue;
    }
    const [flag, inline] = arg.startsWith("--") && arg.includes("=") ? [arg.slice(0, arg.indexOf("=")), arg.slice(arg.indexOf("=") + 1)] : [arg, null];
    if (!VALUED.includes(flag)) throw new Error(`unknown argument '${arg}'`);
    const value = inline ?? argv[++i];
    if (value === undefined || value === "" || (inline === null && value.startsWith("--"))) throw new Error(`${flag} needs a value`);
    options[flag.slice(2).replace(/-(\w)/g, (_, letter) => letter.toUpperCase())] = value;
  }
  if (options.help) return options;
  if (!options.exe) throw new Error(`--exe <path> is required; build the app first:\n  ${BUILD_COMMAND}`);
  if (options.installKind !== null && !INSTALL_KINDS.includes(options.installKind)) {
    throw new Error(`unknown install kind '${options.installKind}'; one of: ${INSTALL_KINDS.join(", ")}`);
  }
  if (options.only !== null && !scenarios.includes(options.only)) {
    throw new Error(`unknown scenario '${options.only}'; one of: ${scenarios.join(", ")}`);
  }
  options.transport ??= Object.keys(TRANSPORTS).find((name) => TRANSPORTS[name] === platform);
  if (!options.transport) throw new Error(`the harness runs on Windows (cdp) or Linux (webdriver), not ${platform}`);
  if (!(options.transport in TRANSPORTS)) throw new Error(`unknown transport '${options.transport}'; one of: ${Object.keys(TRANSPORTS).join(", ")}`);
  if (TRANSPORTS[options.transport] !== platform) {
    throw new Error(`the ${options.transport} transport runs on ${TRANSPORTS[options.transport]} only, not ${platform}`);
  }
  return options;
}
