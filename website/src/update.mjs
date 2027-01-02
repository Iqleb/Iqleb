import { downloadFor, extensionStatus, extensionText, parseHash, updateStatus } from "./resolve.mjs";

const REPOSITORY = "https://github.com/Iqleb/Iqleb";
const RELEASES = `${REPOSITORY}/releases`;
const OS_LABELS = {
  "windows-x64": "Download for Windows (x64)",
  "windows-arm64": "Download for Windows (Arm64)",
  "linux-x64": "Download for Debian/Ubuntu (.deb, x86-64)",
  "linux-arm64": "Download for Debian/Ubuntu (.deb, Arm64)",
  "macos-x64": "Download for macOS (universal .dmg)",
  "macos-arm64": "Download for macOS (universal .dmg)",
};

const result = document.querySelector("#result");

function element(tag, text, attributes = {}) {
  const node = document.createElement(tag);
  if (text) node.textContent = text;
  for (const [name, value] of Object.entries(attributes)) node.setAttribute(name, value);
  return node;
}

function paragraph(...parts) {
  const node = element("p");
  node.append(...parts);
  return node;
}

const link = (text, href, attributes = {}) => element("a", text, { href, ...attributes });

function section(title, ...children) {
  const node = element("section");
  node.append(element("h2", title), ...children);
  return node;
}

function list(items) {
  const node = element("ul");
  for (const item of items) {
    const entry = element("li");
    entry.append(...[item].flat());
    node.append(entry);
  }
  return node;
}

function versionSection(latest, status) {
  if (status.state === "none") {
    return section(
      "No release yet",
      paragraph("Iqleb has no published release, so there is nothing to download. You can ", link("build it from source", `${REPOSITORY}/blob/main/CONTRIBUTING.md#prerequisites`), "."),
    );
  }
  const release = link(`Release notes for ${latest.version}`, latest.releaseUrl);
  if (status.state === "current") return section("You are up to date", paragraph(`${latest.version} is the latest release. `, release));
  if (status.state === "newer") {
    return section("You are up to date", paragraph(`Your version is newer than the latest release, ${latest.version}. `, release));
  }
  if (status.state === "latest") return section(`Latest release: ${latest.version}`, paragraph(release));
  const children = [paragraph(release)];
  if (status.added.length) {
    const added = list(status.added.map((ext) => element("code", `.${ext}`)));
    added.className = "chips";
    children.push(element("h3", "Newly read file extensions"), added);
  }
  if (status.releases.length) {
    children.push(
      element("h3", "Changes since your version"),
      list(
        status.releases.map(({ version, url, changes }) => {
          const counts = Object.entries(changes).map(([name, count]) => `${name}: ${count}`);
          return [link(version, url), counts.length ? ` — ${counts.join(", ")}` : ""];
        }),
      ),
    );
  }
  return section(`Version ${latest.version} is available`, ...children);
}

function downloadSection(latest, os) {
  if (latest.status !== "released") return null;
  const download = downloadFor(latest, os);
  const releases = paragraph(link("All releases and checksums", RELEASES));
  if (download.state === "missing") {
    return section("No download for your platform", paragraph("The latest release has no build for this platform."), releases);
  }
  if (download.state === "available") {
    const children = [paragraph(link(OS_LABELS[os], download.asset.url, { class: "button" }))];
    if (os.startsWith("linux")) {
      children.push(paragraph("For another x86-64 distribution, try the command-line tarball from the ", link("releases page", latest.releaseUrl), ". It is built on Ubuntu and was not tested on other distributions."));
    }
    return section("Download", ...children, releases);
  }
  const unique = new Map(
    Object.entries(latest.downloads)
      .filter(([, asset]) => asset)
      .map(([key, asset]) => [asset.url, [link(OS_LABELS[key], asset.url)]]),
  );
  return section("Downloads", list([...unique.values()]), releases);
}

function extensionSection(formats, ext, version) {
  if (!ext) return null;
  const status = extensionStatus(formats, ext, version);
  const children = [paragraph(extensionText(status, ext))];
  for (const option of status.extras ?? []) children.push(paragraph("It can also be read with ", element("code", option), "."));
  if (status.status === "unknown" || status.status === "unsupported") {
    children.push(paragraph(link("Request a format", `${REPOSITORY}/issues/new/choose`)));
  }
  return section("Your file", ...children);
}

async function load(name) {
  const response = await fetch(name);
  if (!response.ok) throw new Error(`${name}: ${response.status}`);
  const data = await response.json();
  if (data.schema !== 1) throw new Error(`${name}: unknown schema`);
  return data;
}

const data = Promise.all([load("latest.json"), load("formats.json")]);

async function render() {
  try {
    const [latest, formats] = await data;
    const { v, os, ext } = parseHash(location.hash);
    const status = updateStatus(latest, formats, v);
    const upToDate = status.state === "current" || status.state === "newer";
    const sections = [
      versionSection(latest, status),
      upToDate ? null : downloadSection(latest, os),
      extensionSection(formats, ext, v),
    ];
    result.replaceChildren(...sections.filter(Boolean));
  } catch {
    result.replaceChildren(paragraph("This page could not read the release information. See the ", link("releases page", RELEASES), "."));
  }
}

document.querySelector(".skip").addEventListener("click", (event) => {
  event.preventDefault();
  document.querySelector("#main").focus();
});
addEventListener("hashchange", render);
render();
