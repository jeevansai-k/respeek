// Respeek website. No dependencies; the page reads fine without this file.
const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
const $ = (s, root = document) => root.querySelector(s);
const $$ = (s, root = document) => [...root.querySelectorAll(s)];

/** Run `fn` once, the first time `el` comes on screen. */
function onceVisible(el, fn, options) {
  if (!el) return;
  const io = new IntersectionObserver((entries) => {
    if (!entries.some((e) => e.isIntersecting)) return;
    io.disconnect();
    fn(el);
  }, options);
  io.observe(el);
}

// ---------- Menu ----------
const nav = $("#nav");
const toggle = $(".nav-toggle");
const setMenu = (open) => {
  nav.classList.toggle("open", open);
  toggle.setAttribute("aria-expanded", String(open));
};
toggle.addEventListener("click", () => setMenu(!nav.classList.contains("open")));
$("#nav-links").addEventListener("click", (e) => e.target.closest("a") && setMenu(false));
addEventListener("keydown", (e) => {
  if (e.key === "Escape" && nav.classList.contains("open")) {
    setMenu(false);
    toggle.focus();
  }
});

// ---------- Live demo: the app's real interface with sample readings ----------
// Loaded shortly before it scrolls into view. Narrow screens hide the section, so nothing loads there.
const demo = $("#demo-frame");
onceVisible(demo, () => {
  const frame = document.createElement("iframe");
  frame.title = "Respeek running with sample readings";
  frame.src = demo.dataset.src;
  demo.append(frame);
}, { rootMargin: "300px" });

// ---------- Apps / Services ----------
const tabs = $$('[role="tab"]');
function select(tab) {
  for (const t of tabs) {
    const on = t === tab;
    t.setAttribute("aria-selected", String(on));
    t.tabIndex = on ? 0 : -1;
    document.getElementById(t.getAttribute("aria-controls")).hidden = !on;
  }
}
tabs.forEach((tab, i) => {
  tab.addEventListener("click", () => select(tab));
  tab.addEventListener("keydown", (e) => {
    const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key];
    if (!step) return;
    const next = tabs[(i + step + tabs.length) % tabs.length];
    select(next);
    next.focus();
  });
});

// ---------- Readings travel through the diagram: three passes, and again on hover ----------
const flow = $("#flow");
const play = () => {
  flow.classList.remove("play");
  void flow.offsetWidth;
  flow.classList.add("play");
};
onceVisible(flow, play, { threshold: 0.5 });
flow.addEventListener("pointerenter", play);

// ---------- Figures roll into place once ----------
if (!calm) {
  onceVisible($("#figures"), (box) => {
    for (const dd of $$("[data-roll]", box)) {
      const text = dd.textContent;
      dd.setAttribute("aria-label", text);
      dd.setAttribute("role", "text");
      dd.replaceChildren(...[...text].map((c) => {
        if (!/\d/.test(c)) return document.createTextNode(c);
        const roll = document.createElement("span");
        roll.className = "roll";
        roll.ariaHidden = "true";
        const strip = document.createElement("i");
        for (let n = 0; n <= Number(c) + 10; n++) strip.append(Object.assign(document.createElement("span"), { textContent: n % 10 }));
        roll.append(strip);
        requestAnimationFrame(() => requestAnimationFrame(() => (strip.style.transform = `translateY(${-(Number(c) + 10) * 1.1}em)`)));
        return roll;
      }));
    }
  }, { threshold: 0.6 });
}

// ---------- Copy buttons ----------
for (const button of $$("[data-copy]")) {
  button.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(document.getElementById(button.dataset.copy).textContent.trim());
      button.textContent = "Copied";
    } catch {
      button.textContent = "Press Ctrl+C";
      getSelection().selectAllChildren(document.getElementById(button.dataset.copy));
    }
    setTimeout(() => (button.textContent = "Copy"), 1800);
  });
}
