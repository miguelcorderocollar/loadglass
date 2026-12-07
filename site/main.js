// Site behaviour: copy buttons, scroll reveal, the live hero panel, the
// terminal type-on, and the screenshot lightbox. Everything here is an
// enhancement; the page reads fine without it.
window.siteReady = true;

const reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)");
const finePointer = window.matchMedia("(hover: hover) and (pointer: fine)");
const EASE_OUT = "cubic-bezier(0.23, 1, 0.32, 1)";

// One polite live region for status messages (copy results).
const live = document.createElement("p");
live.className = "sr-only";
live.setAttribute("aria-live", "polite");
document.body.append(live);

// ── Copy buttons ──────────────────────────────────────────────
document.querySelectorAll("[data-copy]").forEach((button) => {
  const label = document.createElement("span");
  label.className = "copy-label";
  label.textContent = button.textContent;
  button.replaceChildren(label);
  let timer;

  // Swap the label with a short blur/opacity cross-fade so it reads as one morph.
  const setLabel = (text) => {
    if (reduceMotion.matches || !label.animate) { label.textContent = text; return; }
    label.animate([{ opacity: 1, filter: "blur(0)" }, { opacity: 0, filter: "blur(2px)" }], { duration: 90, easing: EASE_OUT })
      .finished.then(() => {
        label.textContent = text;
        label.animate([{ opacity: 0, filter: "blur(2px)" }, { opacity: 1, filter: "blur(0)" }], { duration: 160, easing: EASE_OUT });
      });
  };

  button.addEventListener("click", async () => {
    const source = document.getElementById(button.dataset.copy);
    if (!source) return;
    const text = source.innerText.split("\n").filter((line) => !line.startsWith("#")).join("\n").trim();
    clearTimeout(timer);
    try {
      await navigator.clipboard.writeText(text);
      setLabel("Copied ✓");
      button.classList.add("is-done");
      live.textContent = "Copied to the clipboard.";
    } catch {
      setLabel("Select and copy");
      live.textContent = "Couldn't copy. Select the text and copy it manually.";
    }
    timer = setTimeout(() => {
      setLabel("Copy");
      button.classList.remove("is-done");
    }, 1600);
  });
});

// ── Scroll reveal (once) ──────────────────────────────────────
const revealables = document.querySelectorAll("[data-reveal], [data-reveal-group]");
if ("IntersectionObserver" in window) {
  const io = new IntersectionObserver((entries) => {
    for (const entry of entries) {
      if (!entry.isIntersecting) continue;
      entry.target.classList.add("is-in");
      entry.target.dispatchEvent(new CustomEvent("reveal"));
      io.unobserve(entry.target);
    }
  }, { rootMargin: "0px 0px -12% 0px" });
  revealables.forEach((el) => io.observe(el));
} else {
  revealables.forEach((el) => el.classList.add("is-in"));
}

// ── Hero panel: the selection walks the rows on its own ───────
// Read-only demo data, consistent with the rows and the terminal block.
const INSPECTOR = {
  "api-conventions": { pill: "Active", where: "Skill · workspace acme-web", by: "You", disable: "Per client", remove: "Yes", context: "~21 tokens always · ~46 when used" },
  "old-helper": { pill: "Disabled", tone: "off", where: "Skill · ~/.claude/skills", by: "You", disable: "Off in claude settings", remove: "Yes", context: "0 tokens · not loaded" },
  "pdf-tools": { pill: "Active", where: "Skill · 2 copies differ", by: "You", disable: "Per client", remove: "Yes, per copy", context: "~18 tokens always · ~210 when used" },
  "brand-voice": { pill: "Active", where: "Skill · plugin design-kit", by: "Plugin design-kit", disable: "Turn off the plugin", remove: "With the plugin", context: "~16 tokens always · ~95 when used" },
  "skill-creator": { pill: "Built-in", tone: "builtin", where: "Skill · bundled with Codex", by: "Codex", disable: "No", remove: "No, ships with Codex", context: "~24 tokens always · ~380 when used" },
};

const panel = document.querySelector("[data-panel]");
const rowsList = panel?.querySelector("[data-rows]");
const inspector = panel?.querySelector("[data-inspector]");

if (panel && rowsList && inspector) {
  const rows = [...rowsList.querySelectorAll(".row")];
  const nameOf = (row) => row.querySelector(".nm").firstChild.textContent.trim();
  const cursor = document.createElement("li");
  cursor.className = "row-cursor";
  cursor.setAttribute("aria-hidden", "true");
  rowsList.append(cursor);
  rowsList.classList.add("has-cursor");

  let index = Math.max(0, rows.findIndex((row) => row.classList.contains("is-sel")));
  const placeCursor = () => {
    const row = rows[index];
    cursor.style.transform = `translateY(${row.offsetTop}px)`;
    cursor.style.height = `${row.offsetHeight}px`;
  };

  const fillInspector = (name) => {
    const d = INSPECTOR[name];
    if (!d) return;
    inspector.querySelector(".in-title").textContent = name;
    const pill = inspector.querySelector(".pill");
    pill.textContent = d.pill;
    pill.className = "pill" + (d.tone ? ` is-${d.tone}` : "");
    pill.nextElementSibling.textContent = d.where;
    const [own, clients] = inspector.querySelectorAll("dl");
    const dds = own.querySelectorAll("dd");
    dds[0].textContent = d.by;
    dds[1].textContent = d.disable;
    dds[2].textContent = d.remove;
    clients.querySelector("dd").textContent = d.context;
  };

  const select = (next) => {
    if (next === index) return;
    rows[index].classList.remove("is-sel");
    index = next;
    rows[index].classList.add("is-sel");
    placeCursor();
    const name = nameOf(rows[index]);
    // Exit faster than enter: 110ms out, 200ms in.
    if (reduceMotion.matches || !inspector.animate) { fillInspector(name); return; }
    inspector.getAnimations().forEach((a) => a.cancel());
    const out = inspector.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 110, easing: EASE_OUT, fill: "forwards" });
    out.finished.then(() => {
      fillInspector(name);
      inspector.animate([{ opacity: 0, transform: "translateY(4px)" }, { opacity: 1, transform: "none" }], { duration: 200, easing: EASE_OUT });
      out.cancel();
    }, () => {});
  };

  placeCursor();
  // Rows only change size with the layout; keep the cursor glued to them.
  new ResizeObserver(placeCursor).observe(rowsList);
  document.fonts?.ready.then(placeCursor);

  // Auto-cycle: first move after the entrance settles, then a calm pace.
  // Pauses on hover, when offscreen, when the tab is hidden, and never runs
  // under reduced motion.
  let hovered = false;
  let visible = true;
  let timer;
  const canRun = () => !reduceMotion.matches && !hovered && visible && !document.hidden;
  const schedule = (delay = 3200) => {
    clearTimeout(timer);
    if (canRun()) timer = setTimeout(() => { select((index + 1) % rows.length); schedule(); }, delay);
  };

  panel.addEventListener("pointerenter", () => { hovered = true; clearTimeout(timer); });
  panel.addEventListener("pointerleave", () => { hovered = false; schedule(); });
  // On a real pointer, hovering a row inspects it, like the plugin does.
  rows.forEach((row, i) => row.addEventListener("pointerenter", () => { if (finePointer.matches) select(i); }));
  document.addEventListener("visibilitychange", () => schedule());
  reduceMotion.addEventListener?.("change", () => schedule());
  if ("IntersectionObserver" in window) {
    new IntersectionObserver(([entry]) => { visible = entry.isIntersecting; schedule(); }).observe(panel);
  }
  schedule(2800);
}

// ── Terminal: type the command, then stream the output ────────
const term = document.querySelector("[data-term]");
if (term && !reduceMotion.matches && term.animate && "IntersectionObserver" in window) {
  const code = term.querySelector("pre code");
  const command = term.querySelector(".term-bar b");
  // Each line becomes a span; spans never cross a newline in this block.
  code.innerHTML = code.innerHTML.split("\n").map((line) => `<span class="ln">${line}</span>`).join("\n");
  const lines = [...code.querySelectorAll(".ln")];
  term.classList.add("is-typing");

  let timers = [];
  const finish = () => {
    timers.forEach(clearTimeout);
    command.getAnimations().forEach((a) => a.finish());
    lines.forEach((ln) => ln.classList.add("is-on"));
    term.classList.remove("is-typing");
  };

  term.addEventListener("reveal", () => {
    const chars = command.textContent.length;
    const typing = command.animate(
      [{ clipPath: "inset(0 100% 0 0)" }, { clipPath: "inset(0 0 0 0)" }],
      { duration: chars * 14, easing: `steps(${chars}, end)`, delay: 250, fill: "backwards" },
    );
    typing.finished.then(() => {
      let t = 0;
      lines.forEach((ln, i) => {
        // Blank lines pass quickly; content lines arrive at a CLI-like clip.
        t += ln.textContent.trim() ? 55 : 20;
        timers.push(setTimeout(() => { ln.classList.add("is-on"); if (i === lines.length - 1) finish(); }, t));
      });
    }, () => {});
  }, { once: true });
  // Skippable: a click on the terminal shows everything at once.
  term.addEventListener("click", finish);
}

// ── Screenshot lightbox ───────────────────────────────────────
const shots = document.querySelectorAll("[data-lightbox]");
if (shots.length && typeof HTMLDialogElement === "function") {
  const dialog = document.createElement("dialog");
  dialog.className = "lightbox";
  dialog.setAttribute("aria-label", "Screenshot");
  dialog.innerHTML = '<img alt=""><div class="lightbox-bar"><span></span><button class="btn btn-ghost btn-sm" type="button">Close <kbd>Esc</kbd></button></div>';
  document.body.append(dialog);
  const img = dialog.querySelector("img");
  const caption = dialog.querySelector(".lightbox-bar span");

  shots.forEach((link) => link.addEventListener("click", (event) => {
    event.preventDefault();
    const thumb = link.querySelector("img");
    img.src = link.href;
    img.alt = thumb.alt;
    caption.textContent = link.closest("figure")?.querySelector("figcaption")?.textContent ?? "";
    // showModal traps focus, closes on Esc, and returns focus to the link.
    dialog.showModal();
    dialog.querySelector("button").focus();
  }));
  dialog.querySelector("button").addEventListener("click", () => dialog.close());
  // A click on the backdrop lands on the dialog element itself.
  dialog.addEventListener("click", (event) => { if (event.target === dialog) dialog.close(); });
}
