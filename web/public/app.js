import { burst, hide, shut, still } from "./box.js";
import { teach } from "./guide.js";

const $ = (id) => document.getElementById(id);
const calm = matchMedia("(prefers-reduced-motion: reduce)");

// Suggest the file for this computer, and let people pick another platform.
const chosen = $("chosen");
const menu = $("menu");
const options = [...menu.querySelectorAll("button")];
let system;
const pick = (key) => {
  const option = options.find((o) => o.dataset.key === key);
  for (const o of options) o.setAttribute("aria-checked", o === option);
  chosen.querySelector(".logo").replaceWith(option.querySelector(".logo").cloneNode(true));
  chosen.querySelector("span").replaceWith(option.querySelector("span").cloneNode(true));
  $("download").href = option.dataset.file;
  $("download").setAttribute("download", "");
  system = key;
};
const open = (yes) => {
  menu.hidden = !yes;
  chosen.setAttribute("aria-expanded", yes);
};
chosen.onclick = () => {
  open(menu.hidden);
  if (!menu.hidden) (options.find((o) => o.getAttribute("aria-checked") === "true") ?? options[0]).focus();
};
for (const option of options) {
  option.onclick = () => { pick(option.dataset.key); open(false); $("download").focus(); };
}
$("picker").addEventListener("keydown", (event) => {
  if (event.key === "Escape" && !menu.hidden) { open(false); chosen.focus(); }
  const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
  if (!step) return;
  event.preventDefault();
  if (menu.hidden) return chosen.click();
  const at = options.indexOf(document.activeElement);
  options[(at + step + options.length) % options.length].focus();
});
$("picker").addEventListener("focusout", (event) => {
  if (event.relatedTarget && !$("picker").contains(event.relatedTarget)) open(false);
});
document.addEventListener("pointerdown", (event) => {
  if (!$("picker").contains(event.target)) open(false);
});

const agent = navigator.userAgent;
const apple = /Mac|iPhone|iPad/.test(agent);
const phone = /Android|iPhone|iPad/.test(agent) || (apple && navigator.maxTouchPoints > 1);
const linux = /Linux/.test(agent) && !/Android/.test(agent);
const linuxX64 = linux && /x86_64|x86-64|amd64|x64/i.test(agent);
const here = phone ? null : /Windows/.test(agent) ? "windows" : apple ? "mac" : linuxX64 ? "linux" : null;
const tell = (text) => { $("status").textContent = text; $("status").hidden = false; };
pick(here ?? (linux ? "linux" : apple ? "mac" : "windows"));
if (here) options.find((o) => o.dataset.key === here).querySelector("em").hidden = false;
// Nothing to open on a phone.
$("how").hidden = phone;
if (!here && !phone) tell(linux ? say.linuxUnsupported : say.other);
// A phone can't run her: where the suggestion would be, ask for a computer.
// Picking a file from the menu still works.
if (phone) {
  for (const o of options) o.setAttribute("aria-checked", false);
  chosen.querySelector(".logo").outerHTML = '<svg class="logo" viewBox="0 0 24 24" aria-hidden="true"><path fill-rule="evenodd" d="M3.5 4h17A1.5 1.5 0 0 1 22 5.5v10a1.5 1.5 0 0 1-1.5 1.5h-17A1.5 1.5 0 0 1 2 15.5v-10A1.5 1.5 0 0 1 3.5 4ZM4 6v9h16V6ZM10 17h4v2h3v2H7v-2h3Z"/></svg>';
  chosen.querySelector("span").innerHTML = `<b>${say.desktop}</b><small>${say.desktopWhy}</small>`;
  $("download").setAttribute("href", "#");
  $("download").removeAttribute("download");
  system = null;
}
// Chromium can report the actual architecture even when its user agent is generic.
if (here === "mac" || here === "linux") {
  navigator.userAgentData?.getHighEntropyValues(["architecture", "bitness"]).then(({ architecture, bitness }) => {
    const unsupported = here === "mac" ? architecture === "x86" : architecture === "arm" || bitness === "32";
    if (!unsupported) return;
    for (const o of options) o.querySelector("em").hidden = true;
    tell(here === "mac" ? say.intel : say.linuxUnsupported);
  }).catch(() => {});
}

// Let the download start before showing the setup guide.
$("how").onclick = () => teach(system);
$("download").addEventListener("click", (event) => {
  // Nothing picked yet on a phone: show the choices instead.
  if (!system) {
    event.preventDefault();
    if (menu.hidden) chosen.click();
    return;
  }
  if (!phone) setTimeout(() => teach(system));
});

// The pet herself: the app's own code, sitting in a box on the page.
const stage = $("stage");
const canvas = $("pet");
const note = $("note");
const REACH = 14;
const SEAT = 0.52;
let ratio = 1;
function measure() {
  const page = stage.getBoundingClientRect();
  const title = $("title");
  // On a phone lying on its side the title is out of the way.
  const beside = getComputedStyle(title).position === "absolute";
  const room = page.height - (beside ? 0 : title.offsetHeight) - (beside ? 4 : note.textContent ? 60 : 8);
  const unit = Math.max(60, Math.min(230, (page.width - 12) / 3.4, room / 2.2));
  // On the root, so the floor below the stage uses her pen too.
  document.documentElement.style.setProperty("--unit", `${unit}px`);
  ratio = Math.min(devicePixelRatio || 1, 2);
  return {
    size: [Math.round(page.width * ratio), Math.round(page.height * ratio)],
    scale: unit * ratio,
    floor: unit * SEAT * ratio,
  };
}
measure();
document.fonts.ready.then(measure);

// The box also resizes when the app info opens before WebGL starts.
let pet;
new ResizeObserver(() => {
  const next = measure();
  if (!pet) return;
  [canvas.width, canvas.height] = next.size;
  pet.resize(...next.size, next.scale, next.floor);
}).observe(stage);

async function wake() {
  const { default: load, Stage } = await import("./pet/migu_web.js");
  await load();
  await document.fonts.ready;
  const first = measure();
  [canvas.width, canvas.height] = first.size;
  pet = await Stage.open(canvas, 7, first.scale, first.floor);

  const clock = () => performance.now() / 1000;
  let held = null;
  let over = false;
  // Inside the closed box she keeps quiet and can't be touched.
  let out = calm.matches;
  let running = out;
  const at = (event) => {
    const r = canvas.getBoundingClientRect();
    return [(event.clientX - r.left) * ratio, (event.clientY - r.top) * ratio];
  };
  const inside = ([x, y]) => x >= 0 && y >= 0 && x < canvas.width && y < canvas.height;
  // The front of the box hides her legs.
  const covered = (event) => event.target instanceof Element && event.target.closest("a, button, .card");
  const reach = (event) => (event.pointerType === "mouse" ? 0 : REACH * ratio);
  const away = () => {
    if (over) pet.leave();
    over = false;
    held = null;
    stage.classList.remove("on-her", "holding");
  };
  addEventListener("pointermove", (event) => {
    if (!out || (held !== null && event.pointerId !== held)) return;
    const p = at(event);
    if (held === null && !inside(p)) return away();
    over = true;
    pet.hover(...p, clock());
    if (event.pointerType === "mouse" && held === null) {
      stage.classList.toggle("on-her", !covered(event) && pet.touches(...p, 0));
    }
  });
  stage.addEventListener("pointerdown", (event) => {
    if (!out || event.button !== 0 || held !== null || covered(event)) return;
    const p = at(event);
    if (!pet.touches(...p, reach(event))) return;
    event.preventDefault();
    held = event.pointerId;
    over = true;
    stage.setPointerCapture(held);
    stage.classList.add("holding");
    pet.press(...p, reach(event), clock());
  });
  const drop = (event) => {
    if (event.pointerId === held) {
      pet.release(clock());
      held = null;
      stage.classList.remove("holding");
    }
    if (event.pointerType !== "mouse") away();
  };
  addEventListener("pointerup", drop);
  addEventListener("pointercancel", () => away());
  document.addEventListener("mouseleave", () => { if (held === null) away(); });
  // Holding her must not bring up the system's own touch menus.
  stage.addEventListener("touchstart", (event) => {
    const finger = event.changedTouches[0];
    if (out && !covered(event) && pet.touches(...at(finger), REACH * ratio)) event.preventDefault();
  }, { passive: false });

  let visible = true;
  let last = clock();
  let request = 0;
  const tick = () => {
    request = 0;
    const now = clock();
    if (running) pet.frame(Math.min(now - last, 0.1), now);
    last = now;
    run();
  };
  const run = () => {
    if (visible && !document.hidden && !request) request = requestAnimationFrame(tick);
  };
  const resume = () => { last = clock(); run(); };
  new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting;
    if (!visible) away();
    resume();
  }).observe(canvas);
  document.addEventListener("visibilitychange", resume);
  pet.frame(0, clock());
  stage.classList.add("alive");
  resume();
  if (out) return;

  const appear = async () => {
    await burst(() => { running = true; });
    out = true;
    pet.wave();
  };
  await appear();
  // Knock on the box, and she does it again.
  let seed = 7;
  $("box").querySelector(".card").addEventListener("click", async () => {
    if (!out || held !== null) return;
    away();
    out = false;
    await hide();
    running = false;
    pet.restart(++seed);
    pet.frame(0, clock());
    await appear();
  });
}

const asleep = () => { note.textContent = say.asleep; measure(); };
if (calm.matches) {
  still();
  // Nothing moves until asked.
  const button = document.createElement("button");
  button.type = "button";
  button.textContent = say.wake;
  button.onclick = () => { button.remove(); measure(); wake().catch(asleep); };
  note.replaceChildren(button);
  measure();
} else {
  shut();
  // She shows her face even where she can't move.
  wake().catch(async (error) => { console.error(error); await burst(); asleep(); });
}
