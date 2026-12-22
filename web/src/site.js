import words from "../words.json";

export { words };
export const locales = Object.keys(words);
export const language = (code) => code === "zh" ? "zh-Hans" : code;
export const pageUrl = (site, code) => new URL(code ? `/${code}/` : "/", site).href;

export const repository = "https://github.com/mercen-lee/desktop-migu";
export const profiles = {
  designer: "https://x.com/vocaloid_x39",
  modeler: "https://x.com/B1ue_save",
};

// GitHub resolves "latest" at click time. Keep these filenames in sync with the packagers.
const latest = `${repository}/releases/latest/download/`;
export const downloads = {
  mac: latest + "Desktop-Migu-macOS-arm64.zip",
  windows: latest + "Desktop-Migu-Windows-x64.zip",
  linux: latest + "Desktop-Migu-Linux-x64.tar.gz",
};
