// How to open an unsigned app the first time, played step by step on a drawn
// copy of each system. The stage is 800 by 500 points; everything on it has the
// size it has on a real screen.
import { glyph, picture, tile } from "./glyphs.js";
import { MAC, WINDOWS } from "./system.js";

const $ = (id) => document.getElementById(id);
const dialog = $("guide");
const film = $("film");
const set = $("set");
const calm = matchMedia("(prefers-reduced-motion: reduce)");
const lang = document.documentElement.lang;
const os = { mac: MAC[spoken], windows: WINDOWS[spoken] };

const each = (text, make) => text.split("|").map((entry) => {
  const gap = entry.indexOf(" ");
  return entry ? make(entry.slice(0, gap), entry.slice(gap + 1)) : "<hr>";
}).join("");
// The drawn clocks always show the same moment: 9 March 3939, 3:09 in the morning.
const when = new Date(3939, 2, 9, 3, 9);
const now = (options, tag = lang) => new Intl.DateTimeFormat(tag, options).format(when);
const icon = '<img src="images/icon.png" alt="">';
const lights = '<span class="lights"><i></i><i></i><i></i></span>';
const controls = '<svg class="controls" viewBox="0 0 138 32"><path d="M18 16h10M64 11h10v10H64ZM110 11l10 10M120 11l-10 10"/></svg>';
const hand = `
  <div class="cursor" id="cursor">
    <i class="ring"></i>
    <svg class="pointer" viewBox="0 0 24 32"><path d="M2 2v23l6-5 4 9 4-2-4-9h8Z"/></svg>
    <svg class="mouse" viewBox="0 0 24 32"><path d="M2 12a10 10 0 0 1 20 0v8a10 10 0 0 1-20 0Z"/><path class="right" d="M12 2a10 10 0 0 1 10 10v2H12Z"/></svg>
  </div>`;
// What she shows once she is let in.
const welcome = (bar) => `
  <div class="win migu" data-part="migu">${bar}
    <div class="dots"><i></i><i></i><i></i><i></i><i></i></div>
    <b>${say.call}</b><p>${say.shake}</p><img src="images/still.png" alt=""></div>`;

const desks = {
  mac(t) {
    const [finder, ...menus] = t.menus.split(" ");
    const row = (name, label, value = "") => `<p>${tile(name)}<span>${label}</span><em>${value}</em>${glyph("next")}</p>`;
    const access = (name, label) => `<p class="tall">${tile(name)}<span>${label}<small>${t.none}</small></span>${glyph("next")}</p>`;
    const alert = (part, title, text, buttons) => `
      <div class="win alert" data-part="${part}">${picture("guard")}<i class="help">?</i><b>${title}</b><p>${text}</p>${buttons}</div>`;
    const bar = (title) => `<div class="bar"><span class="pill">${glyph("back")}${glyph("next")}</span><b>${title}</b></div>`;
    return `
    <svg class="scenery" viewBox="0 0 800 500" preserveAspectRatio="none"><path fill="#f6d9b8" d="M0 300h800v200H0Z"/><path fill="#8fb8ad" d="M0 330c90-60 190-70 280 0ZM520 330c70-80 190-100 280-60v60Z"/><path fill="#5f9fb5" d="M0 330h800v170H0Z"/><path fill="none" stroke="#c8503c" stroke-width="5" d="M-40 190Q110 420 250 130 400 480 550 130 690 420 840 190"/><path fill="#c8503c" d="M0 345h800v11H0ZM238 120h10v280h-10ZM254 120h10v280h-10ZM238 150h26v9h-26ZM238 220h26v9h-26ZM538 120h10v280h-10ZM554 120h10v280h-10ZM538 150h26v9h-26ZM538 220h26v9h-26Z"/></svg>
    <div class="menubar"><svg class="logo" viewBox="4 3 17 18"><path d="M16.8 13.1c0-2.2 1.8-3.2 1.9-3.3-1-1.5-2.6-1.7-3.2-1.7-1.4-.1-2.6.8-3.3.8s-1.8-.8-2.9-.8c-1.5 0-2.9.9-3.7 2.2-1.6 2.8-.4 6.9 1.1 9.1.8 1.1 1.7 2.3 2.9 2.3 1.1 0 1.6-.7 3-.7s1.8.7 3 .7c1.3 0 2.1-1.1 2.8-2.2.9-1.3 1.2-2.5 1.2-2.6 0 0-2.7-1-2.8-3.8ZM14.6 6.6c.6-.7 1-1.8.9-2.8-.9 0-2 .6-2.7 1.3-.6.7-1 1.7-.9 2.7 1 0 2-.5 2.7-1.2Z"/></svg>
      <b data-part="front">${finder}</b>${menus.map((name, i) => `<span${i === 3 ? ' data-part="go"' : ""}>${name}</span>`).join("")}<u>${glyph("magnifier")}${glyph("controls")}${now({ month: "short", day: "numeric", weekday: "short" })}&ensp;${now({ hour: "numeric", minute: "2-digit" })}</u></div>
    <div class="win finder"><div class="side">${lights}<small>${t.favorites}</small>
        <p>${glyph("apps")}${t.apps}</p><p>${glyph("desktop")}${t.desktop}</p><p>${glyph("document")}${t.documents}</p><p class="on">${glyph("download")}${t.downloads}</p>
        <small>${t.places}</small><p>${glyph("cloud")}iCloud Drive</p><p>${glyph("disk")}Macintosh HD</p></div>
      <div class="main">${bar(t.downloads)}<span class="pill tools">${glyph("grid")}${glyph("list")}${glyph("columns")}${glyph("gallery")}</span><span class="pill find">${glyph("magnifier")}</span>
        <div class="files"><div class="file" data-part="zip">${picture("maczip")}<span>Desktop-Migu-<wbr>macOS-arm64.zip</span></div>
          <div class="file" data-part="app">${icon}<span>Desktop Migu</span></div></div></div></div>
    <div class="win settings" data-part="settings"><div class="side">${lights}<div class="find">${glyph("magnifier")}${t.search}</div>
        <div class="slide"><div data-part="side"><div class="account">${icon}<b>Migu</b><small>${t.account}</small></div>
          ${each(t.side, (name, label) => `<p${name === "hand" ? ' data-part="privacy"' : name === "general" ? ' data-part="first"' : ""}>${tile(name)}${label}</p>`)}</div></div></div>
      <div class="main"><div data-part="general">${bar(t.side.match(/general ([^|]+)/)[1])}<div class="card">${[7, 9, 6, 8].map((w) => `<p><i class="blank" style="width:${w * 18}px"></i></p>`).join("")}</div></div>
        <div data-part="pane">${bar(t.title)}<div class="slide"><div data-part="rows">
          <div class="card about">${tile("hand")}<span>${t.privacy}<small>${t.control} <a>${t.learn}</a></small></span></div>
          <div class="card">${row("location", t.location, 3)}</div>
          <div class="card">${each(t.rows, access)}</div>
          <div class="card">${row("analytics", t.analytics)}${row("ads", t.ads)}</div>
          <div class="card">${row("location", t.report, t.off)}</div>
          <h4>${t.security}</h4>
          <div class="card"><p><span>${t.from}</span><em>${t.known}</em><i class="knob">${glyph("updown")}</i></p></div>
          <div class="card blocked"><p><span>${t.blocked}</span><u data-part="anyway">${t.anyway}</u></p><small>${t.because}</small></div>
          <div class="card">${row("vault", t.vault, t.on)}${row("accessories", t.accessories, t.ask)}${row("shield", t.background)}</div>
          <div class="card">${row("hand", t.lockdown, t.off)}</div></div></div></div></div></div>
    <div class="dock"><i>${picture("finder")}</i><i>${picture("compass")}</i><i data-part="gear">${picture("gear")}</i><hr><i>${picture("folder")}</i><i>${picture("trash")}</i></div>
    ${alert("alert", t.notOpened, t.unverified, `<u class="blue">${t.trash}</u><u data-part="done">${t.done}</u>`)}
    ${alert("confirm", t.openIt, t.careful, `<u class="blue">${t.trash}</u><u data-part="again">${t.anyway}</u><u>${t.done}</u>`)}
    <div class="win alert" data-part="password">${picture("finger")}<b>${t.title}</b><p>${t.harm}</p><p>${t.allow}</p>
      <div data-part="touch"><u class="blue" data-part="use">${t.usePassword}</u><u>${t.cancel}</u></div>
      <div data-part="typing"><div class="field">Migu</div><div class="field"><span id="dots" data-empty="${t.password}"></span></div><u class="blue" data-part="ok">${t.ok}</u><u>${t.cancel}</u></div></div>
    ${welcome(`<div class="title">${lights}<b>Desktop Migu</b></div>`)}${hand}`;
  },
  windows(t) {
    const [name, date, type, size] = t.columns.split("|");
    const clock = now({ timeStyle: "short" }, t.tag);
    const two = (n) => String(n).padStart(2, "0");
    const day = t.day.replace("yyyy", when.getFullYear())
      .replace("MM", two(when.getMonth() + 1)).replace("M", when.getMonth() + 1)
      .replace("dd", two(when.getDate())).replace("d", when.getDate());
    const place = (image, label, on) => `<p${on ? ' class="on"' : ""}>${picture(image)}${label}</p>`;
    const explorer = (part, title, path, rows, unzip = "") => `
      <div class="win explorer" data-part="${part}"><div class="tabline"><span>${picture(part === "explorer" ? "arrow" : "yellow")}<b>${title}</b>${glyph("shut")}</span>${glyph("add")}${controls}</div>
        <div class="address">${glyph("left")}${glyph("right")}${glyph("up")}${glyph("reload")}<div>${glyph("screen")}${path.map((step) => `${glyph("next")}<span>${step}</span>`).join("")}</div><div class="find"><span>${t.find.replace("{}", title)}</span>${glyph("magnifier")}</div></div>
        <div class="ribbon"><span>${glyph("plus")}${t.make}${glyph("down")}</span><hr>${["cut", "copy", "paste", "rename", "send", "bin"].map(glyph).join("")}<hr><span>${glyph("sort")}${t.sort}${glyph("down")}</span><span>${glyph("lines")}${t.view}${glyph("down")}</span>${unzip}${glyph("more")}</div>
        <div class="places">${place("house", t.home)}${place("pictures", t.gallery)}<hr>${place("desk", t.desktop)}${place("arrow", t.downloads, true)}${place("paper", t.documents)}${place("pictures", t.pictures)}<hr>${place("pc", t.pc)}</div>
        <div class="list"><div class="names"><span>${name}</span><span>${date}</span><span>${type}</span><span>${size}</span></div>${rows}</div></div>`;
    const entry = (part, image, label, kind, kb) => `<div class="entry" data-part="${part}"><span>${image}${label}</span><span>${day} ${clock}</span><span>${kind}</span><span>${kb}</span></div>`;
    const folder = "Desktop-Migu-Windows-x64";
    return `
    <svg class="scenery" viewBox="0 0 800 500"><g transform="translate(430 300)"><ellipse rx="70" ry="210" fill="#0f5fd0" transform="rotate(-62)"/><ellipse rx="70" ry="210" fill="#2f86ee" transform="rotate(58)"/><ellipse rx="66" ry="200" fill="#0a4bb0" transform="rotate(20)"/><ellipse rx="62" ry="190" fill="#4aa3f7" transform="rotate(-22)"/><ellipse rx="46" ry="150" fill="#1c70df"/></g></svg>
    ${explorer("explorer", t.downloads, [t.downloads], entry("zip", picture("winzip"), folder, t.zipped, "26,582KB"), `<hr data-part="split"><span data-part="unzip">${glyph("unzip")}${t.unzip}</span>`)}
    ${explorer("folder", folder, [t.downloads, folder], entry("exe", icon, "Desktop Migu", t.program, "43,394KB"))}
    <div class="win context" data-part="menu"><div class="quick">${each(t.quick, (image, label) => `<span>${glyph(image)}${label}</span>`)}</div>
      ${each(t.menu, (image, label) => `<p${image === "unzip" ? ' data-part="extractMenu"' : ""}>${image === "open" ? picture("yellow") : glyph(image)}${label}${/apply|send|compress/.test(image) ? glyph("next") : ""}</p>`)}<hr><p>${glyph("expand")}${t.more}</p></div>
    <div class="win wizard" data-part="wizard">${glyph("shut")}<div class="name">${glyph("left")}${picture("winzip")}${t.wizard}</div>
      <h4>${t.where}</h4><p>${t.into}</p><div class="row"><div class="field"><span>C:\\Users\\Migu\\Downloads\\${folder}</span></div><u>${t.browse}</u></div>
      <p class="check"><i><svg viewBox="0 0 12 12"><path d="m2.5 6.2 2.4 2.4 4.6-5"/></svg></i>${t.show}</p>
      <div class="buttons"><u class="main" data-part="extract">${t.extract}</u><u>${t.cancel}</u></div></div>
    <div class="win screen" data-part="screen"><i>${glyph("shut")}</i><h4>${t.protected}</h4><p>${t.prevented}</p>
      <p><a data-part="more">${t.info}</a></p>
      <dl data-part="detail"><dt>${t.app}</dt><dd>Desktop Migu.exe</dd><dt>${t.publisher}</dt><dd>${t.unknown}</dd></dl>
      <div class="buttons"><u data-part="run">${t.run}</u><u>${t.dont}</u></div></div>
    ${welcome(`<div class="title">${icon}<span>Desktop Migu</span>${controls}</div>`)}
    <div class="taskbar">${picture("start")}<i>${glyph("magnifier")}</i>${picture("tasks")}<i class="open">${picture("yellow")}</i>
      <div>${glyph("network")}${glyph("volume")}<span>${clock}<br>${day}</span></div></div>
    ${hand}`;
  },
};

// One showing of the film. Starting another leaves the last one waiting for
// a frame that never comes.
let shot = {};
let paused = false;
let still = false;
let system = "mac";
let step = 0;
const never = new Promise(() => {});
const run = (ms, draw = () => {}) => {
  if (still) return draw(1);
  const mine = shot;
  let spent = 0;
  let last = performance.now();
  return new Promise((done) => {
    const tick = (now) => {
      if (mine !== shot) return;
      if (!paused) spent += Math.min(Math.max(now - last, 0), 50);
      last = now;
      draw(Math.min(spent / ms, 1));
      if (spent < ms) requestAnimationFrame(tick);
      else done();
    };
    requestAnimationFrame(tick);
  });
};
const part = (name) => set.querySelector(`[data-part="${name}"]`);
const show = (...names) => names.forEach((name) => { part(name).hidden = false; });
const hide = (...names) => names.forEach((name) => { part(name).hidden = true; });
const mark = (name, kind) => part(name).classList.add(kind);
// How far a long list is scrolled: 0 is its top, 1 its bottom.
const scroll = (name, amount) => {
  const list = part(name);
  const far = Math.max(list.scrollHeight - list.parentElement.clientHeight, 0);
  list.style.transform = `translateY(${-amount * far}px)`;
};
const smooth = (t) => t * t * (3 - 2 * t);

// On a small film the stage is shown closer, and the view follows the hand.
const WIDE = 800;
const TALL = 500;
const at = { x: 0, y: 0 };
const eye = { x: 0, y: 0 };
let scale = 1;
const within = (value, seen, all) => Math.min(Math.max(value - seen / 2, 0), all - seen);
function put() {
  const zoom = Math.min(Math.max(500 / film.clientWidth, 1), 1.75);
  scale = (film.clientWidth / WIDE) * zoom;
  const [x, y] = [within(eye.x, WIDE / zoom, WIDE), within(eye.y, TALL / zoom, TALL)];
  set.style.transform = `scale(${scale}) translate(${-x}px, ${-y}px)`;
  $("cursor").style.translate = `${at.x}px ${at.y}px`;
}
new ResizeObserver(() => { if ($("cursor")) put(); }).observe(film);
// A place on a part, in stage points.
const spot = (name, across = 0.5, down = 0.5) => {
  const all = set.getBoundingClientRect();
  const r = part(name).getBoundingClientRect();
  return { x: (r.left - all.left + r.width * across) / scale, y: (r.top - all.top + r.height * down) / scale };
};
const glide = (from, goal, t) => {
  from.x += (goal.x - from.x) * t;
  from.y += (goal.y - from.y) * t;
};
async function look(name, ms = 450, across = 0.5, down = 0.5) {
  const goal = spot(name, across, down);
  const start = { ...eye };
  await run(ms, (t) => { Object.assign(eye, start); glide(eye, goal, smooth(t)); put(); });
}
async function to(name, ms = 900, across = 0.72, down = 0.66) {
  const goal = spot(name, across, down);
  const [hand, view] = [{ ...at }, { ...eye }];
  await run(ms, (t) => {
    Object.assign(at, hand);
    Object.assign(eye, view);
    glide(at, goal, smooth(t));
    glide(eye, goal, smooth(t));
    put();
  });
  mark(name, "aim");
  await run(550);
}
async function click(name, times = 1) {
  const ring = $("cursor").querySelector(".ring");
  for (let i = 0; i < times; i++) {
    mark(name, "press");
    await run(170, (t) => { ring.style.opacity = 1 - t * 0.4; ring.style.scale = 0.35 + t * 0.65; });
    ring.style.opacity = 0;
    part(name).classList.remove("press");
    await run(90);
  }
  part(name).classList.remove("aim");
  await run(160);
}
// The picture that tells this step by itself, when nothing moves.
const key = () => (still ? never : undefined);
const front = (settings) => {
  part("front").textContent = settings ? os.mac.settings : os.mac.menus.split(" ")[0];
  part("go").hidden = settings;
};

const steps = {
  mac: [
    async () => {
      hide("app", "settings", "alert", "confirm", "password", "migu");
      front(false);
      await look("zip", 1);
      await run(500);
      await to("zip");
      mark("zip", "on");
      await click("zip", 2);
      await run(450);
      part("zip").classList.remove("on");
      show("app");
      mark("app", "on");
      await run(500);
      await to("app");
      await key();
      await click("app", 2);
    },
    async () => {
      hide("settings", "confirm", "password", "migu");
      show("app", "alert");
      front(false);
      mark("app", "on");
      await look("alert");
      await run(1900);
      await to("done");
      await key();
      await click("done");
      hide("alert");
      await run(500);
    },
    async () => {
      hide("settings", "alert", "confirm", "password", "migu", "pane");
      show("app", "general");
      front(false);
      await run(300);
      await to("gear");
      await click("gear");
      show("settings");
      front(true);
      mark("first", "on");
      scroll("side", 0);
      await run(500);
      await to("first", 700);
      part("first").classList.remove("aim");
      await run(1300, (t) => scroll("side", smooth(t)));
      await run(250);
      await to("privacy");
      await key();
      await click("privacy");
      part("first").classList.remove("on");
      mark("privacy", "on");
      hide("general");
      show("pane");
      scroll("rows", 0);
      await run(1000);
    },
    async () => {
      hide("general", "alert", "confirm", "password", "migu");
      show("app", "settings", "pane");
      front(true);
      mark("privacy", "on");
      scroll("side", 1);
      scroll("rows", 0);
      await look("pane", 700);
      await run(1900, (t) => scroll("rows", smooth(t)));
      await run(500);
      await to("anyway");
      await key();
      await click("anyway");
    },
    async () => {
      hide("general", "alert", "password", "migu");
      show("app", "settings", "pane", "confirm");
      front(true);
      mark("privacy", "on");
      scroll("side", 1);
      scroll("rows", 1);
      await look("confirm");
      await run(1500);
      await to("again");
      await key();
      await click("again");
      hide("confirm", "typing");
      $("dots").textContent = "";
      show("password", "touch");
      await run(1300);
      await to("use", 600);
      await click("use");
      hide("touch");
      show("typing");
      await run(400);
      await run(900, (t) => { $("dots").textContent = "●".repeat(Math.round(t * 7)); });
      await to("ok", 600);
      await click("ok");
      hide("password", "settings");
      show("migu");
      await look("migu", 600);
      await run(3000);
    },
  ],
  windows: [
    async () => {
      hide("menu", "wizard", "folder", "screen", "migu", "split", "unzip");
      await look("zip", 1);
      await run(500);
      await to("zip", 900, 0.2, 0.6);
      $("cursor").classList.add("secondary");
      await run(300);
      await click("zip");
      mark("zip", "on");
      show("menu", "split", "unzip");
      await run(900);
      $("cursor").classList.remove("secondary");
      await to("extractMenu", 700, 0.5);
      await key();
      await click("extractMenu");
      hide("menu");
      show("wizard");
      await look("wizard", 450, 0.42);
      await run(1000);
      await to("extract");
      await click("extract");
      hide("wizard");
      show("folder");
      await look("exe", 600);
      await run(300);
    },
    async () => {
      hide("menu", "wizard", "screen", "migu");
      show("folder");
      await run(400);
      await to("exe", 900, 0.2, 0.6);
      mark("exe", "on");
      await key();
      await click("exe", 2);
      await run(300);
    },
    async () => {
      hide("menu", "wizard", "detail", "run", "migu");
      show("folder", "screen", "more");
      mark("exe", "on");
      await look("screen", 450, 0.4, 0.25);
      await run(1800);
      await to("more");
      await key();
      await click("more");
      hide("more");
      show("detail", "run");
      await run(900);
    },
    async () => {
      hide("menu", "wizard", "more", "migu");
      show("folder", "screen", "detail", "run");
      mark("exe", "on");
      await look("screen", 450, 0.4, 0.25);
      await run(900);
      await to("run");
      await key();
      await click("run");
      hide("screen");
      show("migu");
      await look("migu", 600);
      await run(3000);
    },
  ],
};

function button() {
  const stopped = paused || still;
  $("pause").querySelector("path").setAttribute("d", stopped ? "M7 4v16l13-8Z" : "M6 4h4v16H6ZM14 4h4v16h-4Z");
  $("pause").querySelector("span").textContent = stopped ? say.play : say.pause;
}

async function play(from, frozen) {
  const mine = (shot = {});
  still = frozen;
  paused = false;
  button();
  for (let i = from; mine === shot; i = (i + 1) % steps[system].length) {
    step = i;
    for (const node of set.querySelectorAll(".aim, .on, .press")) node.classList.remove("aim", "on", "press");
    $("cursor").classList.remove("secondary");
    $("cursor").querySelector(".ring").style.opacity = 0;
    [...$("steps").children].forEach((item, n) => {
      if (n === i) item.firstElementChild.setAttribute("aria-current", "step");
      else item.firstElementChild.removeAttribute("aria-current");
    });
    await steps[system][i]();
  }
}

function choose(name, frozen) {
  system = name;
  for (const tab of $("tabs").children) tab.setAttribute("aria-pressed", tab.dataset.system === name);
  $("signing-note").hidden = name === "linux";
  $("lesson").hidden = name === "linux";
  $("linux-steps").hidden = name !== "linux";
  if (name === "linux") {
    shot = {};
    $("linux-steps").replaceChildren(...say.linuxSteps.map((text, i) => {
      const item = document.createElement("li");
      item.innerHTML = `<i>${i + 1}</i><span>${text}</span>`;
      return item;
    }));
    return;
  }
  set.innerHTML = desks[name](os[name]);
  set.className = `set ${name}`;
  $("steps").replaceChildren(...say[`${name}Steps`].map((text, i) => {
    const item = document.createElement("li");
    item.innerHTML = `<button type="button"><i>${i + 1}</i><span>${text}</span></button>`;
    item.firstElementChild.onclick = () => play(i, paused || still);
    return item;
  }));
  Object.assign(at, { x: 600, y: 360 });
  Object.assign(eye, at);
  put();
  play(0, frozen);
}

export function teach(name) {
  if (!dialog.open) dialog.showModal();
  choose(name, calm.matches);
}

for (const tab of $("tabs").children) tab.onclick = () => choose(tab.dataset.system, paused || still);
$("pause").onclick = () => {
  if (still) return play(step, false);
  paused = !paused;
  button();
};
$("close").onclick = () => dialog.close();
dialog.addEventListener("close", () => { shot = {}; });
dialog.addEventListener("click", (event) => {
  if (event.target !== dialog || !event.detail) return;
  const r = dialog.getBoundingClientRect();
  const inside = event.clientX > r.left && event.clientX < r.right && event.clientY > r.top && event.clientY < r.bottom;
  if (!inside) dialog.close();
});
