import { downloads, locales, pageUrl, profiles, words } from "../site.js";

export function GET({ site }) {
  const { en } = words;
  const links = locales.map((code) => `- [${words[code].title}](${pageUrl(site, code)})`);
  return new Response(`# Desktop Migu

> ${en.about} ${en.fan} ${en.design} by [${en.designer}](${profiles.designer}). ${en.modeling} by [${en.modeler}](${profiles.modeler}).

${en.playTips}

## Downloads

- [Mac](${downloads.mac}) · ${en.macNeeds}
- [Windows](${downloads.windows}) · ${en.windowsNeeds}
- [Linux](${downloads.linux}) · ${en.linuxNeeds}

## Languages

${links.join("\n")}
`);
}
