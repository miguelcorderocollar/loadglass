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

// ── Install tabs ──────────────────────────────────────────────
// Without JS the option links jump to stacked panels. Here they become ARIA
// tabs (automatic activation, arrow keys), and #install-<surface> picks a tab.
const installTabs = document.querySelector("[data-install-tabs]");
if (installTabs) {
  const list = installTabs.querySelector(".itab-list");
  const tabs = [...list.querySelectorAll(".itab")];
  const panels = tabs.map((tab) => document.getElementById(tab.hash.slice(1)));
  const section = document.getElementById("install");
  if (panels.every(Boolean)) {
    list.setAttribute("role", "tablist");
    tabs.forEach((tab, i) => {
      const panel = panels[i];
      tab.id = `${panel.id}-tab`;
      tab.setAttribute("role", "tab");
      tab.setAttribute("aria-controls", panel.id);
      panel.setAttribute("role", "tabpanel");
      panel.setAttribute("aria-labelledby", tab.id);
    });
    installTabs.classList.add("is-tabs");

    let current = -1;
    const select = (index, { focus = false, updateHash = false } = {}) => {
      if (index !== current) {
        tabs.forEach((tab, i) => {
          const on = i === index;
          tab.setAttribute("aria-selected", String(on));
          tab.tabIndex = on ? 0 : -1;
          panels[i].hidden = !on;
        });
        current = index;
      }
      if (focus) tabs[index].focus();
      if (updateHash) history.replaceState(null, "", `#${panels[index].id}`);
    };
    // The macOS download now lives in the desktop tab; keep old #install-macos links working.
    const hashAliases = { "#install-macos": "#install-desktop" };
    const indexFromHash = () => panels.findIndex((p) => `#${p.id}` === (hashAliases[location.hash] || location.hash));
    const showSection = (smooth) => section.scrollIntoView({ behavior: smooth && !reduceMotion.matches ? "smooth" : "auto", block: "start" });

    const initial = indexFromHash();
    select(initial < 0 ? 0 : initial);
    if (initial >= 0) {
      // The browser may scroll to the fragment after this runs; settle on the section once loaded.
      showSection(false);
      window.addEventListener("load", () => { if (indexFromHash() >= 0) showSection(false); }, { once: true });
    }

    tabs.forEach((tab, i) => {
      tab.addEventListener("click", (event) => { event.preventDefault(); select(i, { updateHash: true }); });
      tab.addEventListener("keydown", (event) => {
        const last = tabs.length - 1;
        const next = { ArrowRight: i === last ? 0 : i + 1, ArrowLeft: i === 0 ? last : i - 1, Home: 0, End: last }[event.key];
        if (next !== undefined) { event.preventDefault(); select(next, { focus: true, updateHash: true }); }
        else if (event.key === " ") { event.preventDefault(); select(i, { updateHash: true }); }
      });
    });

    // Links elsewhere on the page (hero, surface cards) name a surface: open its tab.
    window.addEventListener("hashchange", () => {
      const index = indexFromHash();
      if (index < 0) return;
      select(index);
      showSection(true);
    });
  }
}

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

// ── Hero panel: a working copy of the Omarchy plugin panel ────
// Data: window.LOADGLASS_DEMO, a real scan of the synthetic demo machine
// (tools/site-demo-data.sh). Records, owners, groups, counts, and inspector
// fields follow apps/omarchy/InventoryModel.qml, InventoryList.qml, and
// InventoryDetail.qml; labels come from apps/omarchy/i18n/en.json.
// Passive visitors see the selection walk the rows; the first click or
// focus inside the panel hands it over. Keys act only while focus is inside.
const DEMO = window.LOADGLASS_DEMO;
const panel = document.querySelector("[data-panel]");
if (panel && DEMO) initPanel(panel, DEMO);

function initPanel(panel, demo) {
  const KINDS = [
    { id: "skill", label: "Skills", noun: ["skill", "skills"] },
    { id: "mcp", label: "MCP", noun: ["MCP server", "MCP servers"] },
    { id: "plugin", label: "Plugins", noun: ["plugin", "plugins"] },
  ];
  const OWNERS = [
    { id: "mine", label: "Yours", title: "Installed by you" },
    { id: "plugin", label: "From plugins", title: "From plugins" },
    { id: "harness", label: "Built-in", title: "Built into clients" },
    { id: "distro", label: "Distro", title: "From your distro" },
    { id: "unknown", label: "Other", title: "Unknown origin" },
    { id: "inactive", label: "Inactive", title: "Inactive: not loaded by any client" },
    { id: "all", label: "All", title: "Everything" },
  ];
  const CLIENTS = {
    claude: "Claude Code", codex: "Codex", copilot: "GitHub Copilot", cursor: "Cursor / Grok Build",
    opencode: "OpenCode", vscode: "VS Code", "gemini-cli": "Gemini CLI", windsurf: "Windsurf", zed: "Zed",
    amp: "Amp", crush: "Crush", junie: "Junie", "factory-droid": "Factory Droid", "cline-cli": "Cline",
    "kiro-cli": "Kiro CLI", "qwen-code": "Qwen Code", pi: "Pi", antigravity: "Antigravity", "kilo-code": "Kilo Code",
    "claude-desktop": "Claude Desktop", cowork: "Cowork", "grok-build": "Grok Build CLI", "grok-bot": "Grok Bot", "roo-code": "Roo Code",
  };
  const ICONS = {
    claude: "claude", codex: "codex", copilot: "copilot", cursor: "cursor", opencode: "opencode", vscode: "vscode",
    "gemini-cli": "gemini", windsurf: "windsurf", zed: "zed", junie: "junie", "factory-droid": "factory",
    "cline-cli": "cline", "kiro-cli": "kiro", "qwen-code": "qwen", pi: "pi", antigravity: "antigravity", "kilo-code": "kilo-code",
    "claude-desktop": "claude-desktop", cowork: "microsoft-copilot", "grok-build": "xai", "grok-bot": "grok",
    amp: "amp", crush: "crush", "roo-code": "roo-code",
  };
  const ownerRank = (id) => { const i = OWNERS.findIndex((o) => o.id === id); return i < 0 ? OWNERS.length : i; };
  const ownerTab = (id) => OWNERS.find((o) => o.id === id) || OWNERS[OWNERS.length - 1];
  const clientLabel = (id) => CLIENTS[String(id || "").toLowerCase()] || String(id || "");
  const plural = (n, pair) => `${n} ${n === 1 ? pair[0] : pair[1]}`;

  // ── Model (InventoryModel.qml) ──
  const detected = {};
  (demo.scan?.detectedClients || []).forEach((c) => { detected[c] = true; });
  const normalizedClient = (client) => {
    const v = String(client || "").toLowerCase().trim();
    if (/^[a-z0-9-]{1,40}$/.test(v) && v !== "shared" && CLIENTS[v]) return v;
    for (const id of ["copilot", "claude", "codex", "cursor", "opencode", "vscode"]) if (v.includes(id)) return id;
    return "";
  };

  const ownerOf = (raw) => {
    const control = raw?.control;
    if (!control) return "unknown";
    if (control.state === "inactive") return "inactive";
    switch (control.installedBy) {
      case "user": case "skills-cli": case "sync": return "mine";
      case "plugin": return "plugin";
      case "harness": return "harness";
      case "distro": return "distro";
      default: return "unknown";
    }
  };

  // Off for one agent: the control lists it in disabledFor, or (older
  // snapshots) the whole record is disabled (InventoryModel.qml offFor).
  const offFor = (control, client) => (Array.isArray(control?.disabledFor)
    ? control.disabledFor.map(normalizedClient).includes(client)
    : control?.state === "disabled");

  const makeRecord = (kind, raw, fields) => {
    const c = raw.control || {};
    const owner = ownerOf(raw);
    return {
      kind, id: raw.id || "", name: raw.name || "Unnamed", client: raw.client || "", scope: raw.scope || "",
      owner, ownerRank: ownerRank(owner), ownerTitle: ownerTab(owner).title,
      installedBy: c.installedBy || "", installer: c.installer || "", state: c.state || "active",
      canDisable: c.canDisable || "unknown", canRemove: c.canRemove || "", how: c.how || "",
      configPath: c.configPath || "", pluginId: c.pluginId || "",
      capabilities: raw.capabilities || [], workspace: raw.workspaceName || "", transport: raw.transport || "",
      path: raw.path || "", summary: raw.summary || "", version: raw.version || "",
      marketplaceName: raw.marketplaceName || "", hasSecretRisk: raw.hasSecretRisk === true,
      environmentKeys: raw.environmentKeys || [], endpoint: raw.endpoint || "",
      lockSource: raw.lockfileProvenance ? raw.lockfileProvenance.sourceURL || raw.lockfileProvenance.source || "" : "",
      clients: [], readers: [], canonicalPath: raw.canonicalPath || "", isSymlink: raw.isSymlink === true,
      copyCount: raw.group ? Number(raw.group.copyCount || 1) : 1, drift: raw.group ? raw.group.drift || "none" : "none",
      alwaysOnTokens: raw.contextCost ? Number(raw.contextCost.alwaysOnTokens || 0) : -1,
      fullTokens: raw.contextCost ? Number(raw.contextCost.fullTokens || 0) : -1,
      locations: [], duplicateKind: "", childSkills: 0, childMcps: 0, disambiguator: "", section: "",
      control: c, offClients: null,
      ...fields,
    };
  };

  const records = [];
  // Skills: one record per content (copies with the same content are one
  // skill mounted in several places); the most specific owner leads.
  const groups = new Map();
  for (const s of demo.skills || []) {
    const key = s.contentFingerprint ? `content:${s.contentFingerprint}` : s.canonicalPath ? `target:${s.canonicalPath}` : `id:${s.id}`;
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key).push(s);
  }
  for (const occ of groups.values()) {
    let primary = occ[0];
    for (const next of occ.slice(1)) if (ownerRank(ownerOf(next)) < ownerRank(ownerOf(primary))) primary = next;
    const clients = [...new Set(occ.map((o) => o.primaryClient).filter(Boolean))].sort();
    const readers = new Set();
    const loaded = new Set();
    const off = new Set();
    occ.forEach((o) => [o.primaryClient, ...(o.compatibleClients || [])].forEach((c) => {
      const n = normalizedClient(c);
      if (!n || !detected[n]) return;
      readers.add(n);
      (offFor(o.control, n) ? off : loaded).add(n);
    }));
    const unique = [...new Map(occ.map((o) => [o.path, { path: o.path, canonicalPath: o.canonicalPath || o.path, isSymlink: o.isSymlink === true }])).values()]
      .sort((a, b) => a.path.localeCompare(b.path));
    const record = makeRecord("skill", primary, {
      client: primary.primaryClient || "",
      clients,
      readers: [...readers].sort((a, b) => clientLabel(a).localeCompare(clientLabel(b))),
      locations: unique,
      offClients: [...off].filter((c) => !loaded.has(c)),
    });
    if (unique.length > 1) record.duplicateKind = new Set(unique.map((u) => u.canonicalPath)).size === 1 ? "symlink" : "copy";
    records.push(record);
  }
  for (const m of demo.mcps || []) records.push(makeRecord("mcp", m, { clients: m.client ? [m.client] : [], summary: m.endpoint || "" }));
  for (const p of demo.plugins || []) records.push(makeRecord("plugin", p, { clients: p.compatibleClients?.length ? p.compatibleClients : [p.client] }));
  const byId = new Map(records.filter((r) => r.kind === "plugin").map((r) => [r.id, r]));
  records.forEach((r) => {
    const parent = byId.get(r.pluginId);
    if (parent && r.kind === "skill") parent.childSkills++;
    else if (parent && r.kind === "mcp") parent.childMcps++;
  });
  // Same-named MCP servers and plugins get a short label that tells them apart.
  const dupes = {};
  records.filter((r) => r.kind !== "skill").forEach((r) => {
    const key = `${r.kind}|${r.name.toLowerCase().replace(/_/g, "-")}`;
    (dupes[key] = dupes[key] || []).push(r);
  });
  Object.values(dupes).filter((g) => g.length > 1).forEach((g) => {
    const byClient = new Set(g.map((r) => r.client)).size === g.length;
    g.forEach((r) => {
      r.disambiguator = r.pluginId && r.installer ? `${r.installer} plugin` : byClient ? clientLabel(r.client) : "";
    });
  });

  // Distro and Other only appear when something has that owner (the plugin
  // hides Other the same way); Inactive stays as a place to look.
  const presentOwners = new Set(records.map((r) => r.owner));
  const ownerChoices = OWNERS.filter((o) => (o.id !== "distro" && o.id !== "unknown") || presentOwners.has(o.id));

  const pluginOf = (r) => (r && r.kind !== "plugin" && r.pluginId ? byId.get(r.pluginId) || null : null);
  const pluginChildren = (r) => records.filter((c) => (c.kind === "skill" || c.kind === "mcp") && c.pluginId === r.id)
    .sort((a, b) => (a.kind === b.kind ? a.name.localeCompare(b.name) : a.kind === "skill" ? -1 : 1));
  const pluginParts = (r) => {
    const parts = [];
    if (r.childSkills > 0) parts.push(plural(r.childSkills, KINDS[0].noun));
    if (r.childMcps > 0) parts.push(plural(r.childMcps, KINDS[1].noun));
    r.capabilities.forEach((cap) => {
      if (cap === "Skills" || cap === "MCP servers") return;
      const label = cap.startsWith("LSP") ? cap : cap.toLowerCase();
      if (!parts.includes(label)) parts.push(label);
    });
    return parts;
  };

  const ownerMatches = (r, owner) => (owner === "all" ? r.owner !== "inactive" : r.owner === owner);
  const matches = (r, q) => !q || [r.name, r.summary, r.client, r.clients.join(" "), r.installer, r.path,
    r.locations.map((l) => l.path).join(" "), r.endpoint].join(" ").toLowerCase().includes(q);

  const state = { kind: "skill", owner: "all", query: "", selected: 0 };

  function view() {
    const q = state.query.trim().toLowerCase();
    const kindCounts = {};
    const ownerCounts = {};
    for (const r of records) {
      if (!matches(r, q)) continue;
      if (ownerMatches(r, state.owner)) kindCounts[r.kind] = (kindCounts[r.kind] || 0) + 1;
      if (r.kind === state.kind) {
        ownerCounts[r.owner] = (ownerCounts[r.owner] || 0) + 1;
        if (r.owner !== "inactive") ownerCounts.all = (ownerCounts.all || 0) + 1;
      }
    }
    const visible = records.filter((r) => r.kind === state.kind && ownerMatches(r, state.owner) && matches(r, q));
    // Section headers: owner groups under All, plugin names under the
    // plugin-provided owners; a lone header only repeats the tab.
    visible.forEach((r) => {
      if (state.owner === "all") r.section = r.ownerTitle;
      else if (["plugin", "harness", "inactive"].includes(state.owner) && r.kind !== "plugin" && r.installer) {
        const client = clientLabel(r.client);
        const source = r.pluginId ? `${r.installer} plugin` : clientLabel(r.installer);
        r.section = source === client ? client : `${source} · ${client}`;
      } else r.section = "";
    });
    if (visible.length && visible.every((r) => r.section === visible[0].section)) visible.forEach((r) => { r.section = ""; });
    visible.sort((a, b) => a.ownerRank - b.ownerRank || a.section.localeCompare(b.section)
      || a.name.toLowerCase().localeCompare(b.name.toLowerCase()));
    // Where an empty search does match.
    let elsewhere = "";
    if (!visible.length && q) {
      const byKind = {};
      let otherOwners = 0;
      for (const r of records) {
        if (!matches(r, q)) continue;
        if (r.kind !== state.kind) { if (ownerMatches(r, state.owner)) byKind[r.kind] = (byKind[r.kind] || 0) + 1; }
        else if (!ownerMatches(r, state.owner)) otherOwners++;
      }
      const parts = KINDS.filter((k) => byKind[k.id]).map((k) => plural(byKind[k.id], k.noun));
      if (otherOwners) parts.push(`${otherOwners} in ${otherOwners === 1 ? "another owner group" : "other owner groups"}`);
      elsewhere = parts.join(" · ");
    }
    return { kindCounts, ownerCounts, visible, elsewhere };
  }

  // ── Labels (InventoryModel.qml / InventoryList.qml) ──
  const ownerSentence = (r) => {
    switch (r.installedBy) {
      case "user": return "You";
      case "skills-cli": return "You, with the skills CLI";
      case "sync": return r.installer ? `Synced from ${r.installer}` : "Synced from your account";
      case "plugin": return `The ${r.installer} plugin`;
      case "harness": return r.pluginId ? `${clientLabel(r.client)}, built-in ${r.installer} plugin`
        : r.installer ? `${clientLabel(r.installer)}, built in` : "The client, built in";
      case "distro": return r.installer === "omarchy" ? "Omarchy" : r.installer || "Your distro";
      default: return "Unknown";
    }
  };
  const stateLabel = (s) => ({ active: "Active", disabled: "Disabled", inactive: "Inactive", installed: "Installed" })[s] || "";
  const copyRoot = (path) => { const i = path.lastIndexOf("/skills/"); return i > 0 ? path.slice(0, i + 7) : path; };
  const subtitle = (r) => {
    const lead = r.disambiguator ? `${r.disambiguator} · ` : "";
    if (r.kind === "plugin") {
      const parts = pluginParts(r);
      if (r.marketplaceName) parts.push(r.marketplaceName);
      const head = parts.join(" · ");
      return lead + (head ? head + (r.summary ? ` — ${r.summary}` : "") : r.summary);
    }
    if (r.kind === "mcp") return `${lead}${r.transport} · ${r.endpoint || r.summary}`;
    const text = r.summary.replace(/\s+/g, " ").trim();
    if (r.drift !== "none" && r.copyCount > 1) return lead + copyRoot(r.path) + (text ? ` — ${text}` : "");
    return lead + (text || r.path);
  };
  const badge = (r) => (shownState(r) === "disabled" ? "disabled" : r.state === "inactive" && state.owner !== "inactive" ? "inactive" : "");
  const copies = (r) => {
    const n = Math.max(r.copyCount, r.locations.length || 1);
    return n < 2 ? "" : `×${n}${r.copyCount > 1 && r.drift !== "none" ? " ≠" : ""}`;
  };
  // Logos: installed readers (skills), else installed clients.
  const identities = (r) => {
    const listed = r.readers.length ? r.readers : r.clients.length ? r.clients : [r.client];
    return [...new Set(listed.map(normalizedClient).filter((c) => c && detected[c]))];
  };
  const offOf = (r) => r.offClients || identities(r).filter((c) => offFor(r.control, c));
  // Off for some agents but loaded by others reads as on, with those logos faded.
  const shownState = (r) => {
    if (r.state !== "disabled") return r.state;
    const off = offOf(r);
    return off.length && identities(r).some((c) => !off.includes(c)) ? "active" : r.state;
  };
  const tokenCount = (n) => (n >= 1000 ? `${Math.round(n / 100) / 10}k` : String(n));
  const metaLine = (r) => {
    const parts = [{ skill: "Skill", mcp: "MCP server", plugin: "Plugin" }[r.kind]];
    if (r.kind === "mcp" && r.transport) parts.push(r.transport);
    if (r.kind === "plugin" && r.client) parts.push(clientLabel(r.client));
    if (r.scope) parts.push(r.workspace ? `Workspace ${r.workspace}` : r.scope === "global" ? "Global" : r.scope);
    if (r.version) parts.push(`v${r.version}`);
    return parts.join(" · ");
  };

  // ── DOM helpers (text only; nothing from the data goes through innerHTML) ──
  const el = (tag, className, text) => {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text != null) node.textContent = text;
    return node;
  };
  // Text with the search query marked.
  const marked = (tag, className, text, query) => {
    const node = el(tag, className);
    const q = query.trim().toLowerCase();
    if (!q) { node.textContent = text; return node; }
    const lower = text.toLowerCase();
    let at = 0;
    for (let i = lower.indexOf(q); i !== -1; i = lower.indexOf(q, at)) {
      if (i > at) node.append(text.slice(at, i));
      node.append(el("mark", null, text.slice(i, i + q.length)));
      at = i + q.length;
    }
    node.append(text.slice(at));
    return node;
  };
  const logo = (client, off = false, size = 13) => {
    const icon = ICONS[client];
    if (!icon) {
      const txt = el("span", `lg-txt${off ? " is-off" : ""}`, clientLabel(client).slice(0, 2));
      txt.title = clientLabel(client) + (off ? " · off" : "");
      return txt;
    }
    const img = el("img", off ? "is-off" : null);
    img.src = `assets/clients/${icon}.svg`;
    img.alt = "";
    img.title = clientLabel(client) + (off ? " · off" : "");
    img.width = size;
    img.height = size;
    return img;
  };

  // ── Build the interactive shell over the static fallback ──
  const uid = "lg-demo";
  panel.setAttribute("aria-label", "Loadglass panel demo, with a synthetic machine's skills, MCP servers, and plugins");
  panel.classList.add("is-live");

  const head = panel.querySelector(".panel-head");
  const searchBox = el("label", "panel-search");
  searchBox.append(el("span", "glyph", "⌕"));
  const search = el("input");
  search.type = "search";
  search.placeholder = "Search names, descriptions, paths…";
  search.setAttribute("aria-label", "Search the demo inventory");
  search.autocomplete = "off";
  search.spellcheck = false;
  searchBox.append(search);
  const slashKey = el("kbd", null, "/");
  slashKey.setAttribute("aria-hidden", "true");
  searchBox.append(slashKey);
  head.querySelector(".panel-search").replaceWith(searchBox);
  head.querySelector(".panel-btn")?.setAttribute("aria-hidden", "true");

  const tabsRow = panel.querySelector(".panel-tabs");
  tabsRow.replaceChildren();
  const kindList = el("div", "tab-set");
  kindList.setAttribute("role", "tablist");
  kindList.setAttribute("aria-label", "Type");
  const kindTabs = KINDS.map((k) => {
    const b = el("button", "tab");
    b.type = "button";
    b.id = `${uid}-tab-${k.id}`;
    b.setAttribute("role", "tab");
    b.setAttribute("aria-controls", `${uid}-list`);
    b.append(k.label, " ", el("i"));
    b.addEventListener("click", () => setKind(k.id));
    kindList.append(b);
    return b;
  });
  const ownerList = el("div", "tab-set tab-owners");
  ownerList.setAttribute("role", "group");
  ownerList.setAttribute("aria-label", "Owner");
  const ownerTabs = ownerChoices.map((o) => {
    const b = el("button", "tab");
    b.type = "button";
    b.title = o.title;
    b.append(o.label, " ", el("i"));
    // Like a filter: a second click on the chosen owner goes back to All.
    b.addEventListener("click", () => setOwner(state.owner === o.id && o.id !== "all" ? "all" : o.id));
    ownerList.append(b);
    return b;
  });
  tabsRow.append(kindList, el("span", "tab-spacer"), ownerList);

  const body = panel.querySelector(".panel-body");
  body.setAttribute("role", "tabpanel");
  const list = panel.querySelector("[data-rows]");
  list.replaceChildren();
  list.id = `${uid}-list`;
  list.tabIndex = 0;
  list.setAttribute("role", "listbox");
  const cursor = el("li", "row-cursor");
  cursor.setAttribute("aria-hidden", "true");
  list.classList.add("has-cursor");
  const empty = el("div", "panel-empty");
  empty.hidden = true;
  list.after(empty);
  const inspector = panel.querySelector("[data-inspector]");
  inspector.replaceChildren();
  // A scrolling region keyboard users can reach.
  inspector.tabIndex = 0;
  inspector.setAttribute("role", "region");
  inspector.setAttribute("aria-label", "Details");

  const foot = panel.querySelector(".panel-foot");
  const status = el("span", "foot-status");
  status.setAttribute("aria-live", "polite");
  const keys = el("span", "keys hide-sm");
  keys.setAttribute("aria-hidden", "true");
  foot.replaceChildren(status, keys);

  // The one cue that this is live: a small "try it" tag, gone on first use.
  const cue = el("span", "panel-try", "try it");
  cue.setAttribute("aria-hidden", "true");
  panel.append(cue);

  // ── Render ──
  let current = view();
  let rowsEls = [];

  function render({ keepScroll = false } = {}) {
    current = view();
    const { kindCounts, ownerCounts, visible } = current;
    state.selected = Math.max(0, Math.min(state.selected, visible.length - 1));

    KINDS.forEach((k, i) => {
      const on = state.kind === k.id;
      const n = kindCounts[k.id] || 0;
      kindTabs[i].classList.toggle("is-on", on);
      kindTabs[i].classList.toggle("is-dim", n === 0);
      kindTabs[i].setAttribute("aria-selected", String(on));
      kindTabs[i].tabIndex = on ? 0 : -1;
      kindTabs[i].querySelector("i").textContent = n;
      if (on) body.setAttribute("aria-labelledby", kindTabs[i].id);
    });
    ownerChoices.forEach((o, i) => {
      const on = state.owner === o.id;
      const n = ownerCounts[o.id] || 0;
      ownerTabs[i].classList.toggle("is-on", on);
      ownerTabs[i].classList.toggle("is-dim", n === 0);
      ownerTabs[i].setAttribute("aria-pressed", String(on));
      ownerTabs[i].querySelector("i").textContent = n;
    });
    list.setAttribute("aria-label", `${KINDS.find((k) => k.id === state.kind).label}, ${ownerTab(state.owner).title}`);

    const items = [];
    rowsEls = [];
    let lastSection = null;
    visible.forEach((r, i) => {
      if (r.section && r.section !== lastSection) {
        const g = el("li", "group", r.section);
        g.setAttribute("role", "presentation");
        items.push(g);
      }
      lastSection = r.section;
      const row = el("li", "row");
      row.id = `${uid}-opt-${i}`;
      row.setAttribute("role", "option");
      row.dataset.index = i;
      const dot = el("span", `st ${shownState(r) === "disabled" || r.state === "inactive" ? "off" : "on"}`);
      const nm = el("span", "nm");
      nm.append(marked("span", "nm-name", r.name, state.query), marked("small", null, subtitle(r), state.query));
      const lg = el("span", "lg");
      if (r.hasSecretRisk) lg.append(el("em", "warn", "⚠ secret"));
      const b = badge(r);
      if (b) lg.append(el("em", null, b));
      const c = copies(r);
      if (c) lg.append(el("em", c.endsWith("≠") ? "warn" : null, c));
      const ids = identities(r);
      const offIds = offOf(r);
      ids.slice(0, 3).forEach((id) => lg.append(logo(id, offIds.includes(id))));
      if (ids.length > 3) lg.append(el("b", null, `+${ids.length - 3}`));
      row.append(dot, nm, lg);
      items.push(row);
      rowsEls.push(row);
    });
    list.replaceChildren(...items, cursor);
    list.hidden = !visible.length;
    renderEmpty();
    renderFoot();
    select(state.selected, { force: true, instant: true, keepScroll });
  }

  function renderEmpty() {
    const { visible, elsewhere } = current;
    empty.hidden = visible.length > 0;
    inspector.hidden = !visible.length;
    if (visible.length) return;
    const q = state.query.trim();
    const lines = [];
    if (elsewhere) lines.push(`Matches elsewhere: ${elsewhere} · ←→ switches type, o owner group`);
    else lines.push(state.owner === "all" ? "←→ switches type." : "o switches owner group, ←→ switches type.");
    const out = [el("p", "empty-glyph", "∅"), el("p", "empty-title", q ? `Nothing matches “${q}”.` : "Nothing here.")];
    lines.forEach((line) => out.push(el("p", "empty-hint", line)));
    const actions = el("p", "empty-actions");
    if (q) {
      const clear = el("button", "panel-btn", "Clear search ");
      clear.type = "button";
      clear.append(el("kbd", null, "esc"));
      clear.addEventListener("click", () => { clearSearch(); list.focus(); });
      actions.append(clear);
    }
    if (state.owner !== "all" || q) {
      const reset = el("button", "panel-btn", "Clear filters ");
      reset.type = "button";
      reset.append(el("kbd", null, "x"));
      reset.addEventListener("click", () => { clearFilters(); list.focus(); });
      actions.append(reset);
    }
    out.push(actions);
    empty.replaceChildren(...out);
  }

  function renderFoot() {
    const { visible } = current;
    const parts = [];
    const done = new Date(demo.scan?.completedAt || "");
    parts.push(isNaN(done) ? "Scanned" : `Scanned ${done.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" })}`);
    parts.push(`${visible.length} shown`);
    // Always-on context of the skills in view (InventoryModel contextSummary).
    const skills = visible.filter((r) => r.kind === "skill" && r.alwaysOnTokens >= 0 && r.owner !== "inactive");
    if (skills.length) {
      const tokens = skills.reduce((sum, r) => sum + r.alwaysOnTokens, 0);
      parts.push(`~${tokenCount(tokens)} token${tokens === 1 ? "" : "s"} always loaded`);
    }
    status.textContent = parts.join(" · ");
    // The plugin's key hints, only those that work here.
    const hints = [["↑↓", "move"], ["/", "search"], ["←→", "type"], ["o", "owner"]];
    if (pluginOf(visible[state.selected])) hints.push(["p", "plugin"]);
    if (state.query || state.owner !== "all") hints.push(["esc", "clear"]);
    keys.replaceChildren(...hints.flatMap(([k, label]) => [el("kbd", null, k), ` ${label} `]));
  }

  // ── Inspector (InventoryDetail.qml) ──
  const fields = (pairs) => {
    const dl = el("dl");
    pairs.filter(([, v]) => v).forEach(([k, v, cls]) => {
      const dd = el("dd", cls || null);
      if (typeof v === "string") dd.textContent = v; else dd.append(v);
      dl.append(el("dt", null, k), dd);
    });
    return dl.childElementCount ? dl : null;
  };
  const chip = (target) => {
    const b = el("button", "in-chip", target.name);
    b.type = "button";
    b.prepend(el("span", "mut", target.kind === "mcp" ? "MCP " : target.kind === "plugin" ? "plugin " : "skill "));
    b.addEventListener("click", () => reveal(target));
    return b;
  };

  // Who put it here, and from where: "You, with the skills CLI · owner/repo".
  const sourceLine = (r) => (r.kind === "plugin"
    ? [r.marketplaceName, r.lockSource]
    : [ownerSentence(r), r.lockSource.replace(/^https:\/\/github\.com\//, "").replace(/\.git$/, "")]
  ).filter(Boolean).join(" · ");

  // The ⋯ menu: what the app offers for this record. Here it only explains;
  // in the apps each entry opens a dry-run plan first.
  const menuItems = (r) => {
    const change = [];
    if (r.kind === "skill" && r.installedBy === "skills-cli") change.push("Update");
    if (r.kind === "skill") change.push("Add to agent…");
    if (r.canDisable !== "no") change.push("Turn on or off for an agent…");
    if (r.kind === "skill" && r.copyCount > 1) change.push("Keep this copy…");
    const open = r.kind === "mcp" ? ["Open config file", "Copy command or URL"] : ["Open folder", "Copy path"];
    if (pluginOf(r)) open.push("Show its plugin");
    const danger = r.canRemove === "yes" ? ["Remove…"] : [];
    return [change, open, danger].filter((g) => g.length);
  };
  let menu = null;
  const closeMenu = (refocus = false) => {
    if (!menu) return;
    const button = menu.previousElementSibling;
    menu.remove();
    menu = null;
    button?.setAttribute("aria-expanded", "false");
    if (refocus) button?.focus();
  };
  const openMenu = (r, button) => {
    closeMenu();
    menu = el("div", "in-menu");
    menu.setAttribute("role", "menu");
    menu.setAttribute("aria-label", "Actions");
    menuItems(r).forEach((group, i) => {
      if (i) menu.append(el("hr"));
      group.forEach((label) => {
        const item = el("button", `in-menu-item${label === "Remove…" ? " is-danger" : ""}`, label);
        item.type = "button";
        item.setAttribute("role", "menuitem");
        item.tabIndex = -1;
        item.addEventListener("click", () => closeMenu(true));
        menu.append(item);
      });
    });
    menu.append(el("p", "in-menu-note", "In the app, each action shows its dry-run plan first."));
    button.after(menu);
    button.setAttribute("aria-expanded", "true");
    menu.querySelector("button")?.focus();
  };
  document.addEventListener("pointerdown", (event) => {
    if (menu && !event.target.closest?.(".in-menu, .in-more")) closeMenu();
  });

  function fillInspector(r) {
    closeMenu();
    if (!r) { inspector.replaceChildren(el("p", "mut", "Select a record to see who installed it and how to turn it off.")); return; }
    const top = el("div", "in-top");
    const more = el("button", "in-more", "⋯");
    more.type = "button";
    more.title = "Actions (.)";
    more.setAttribute("aria-label", "Actions");
    more.setAttribute("aria-haspopup", "menu");
    more.setAttribute("aria-expanded", "false");
    more.addEventListener("click", () => (menu ? closeMenu() : openMenu(r, more)));
    top.append(el("p", "in-title", r.name), more);
    const out = [top];
    const meta = el("p", "in-meta");
    const shown = shownState(r);
    const pill = el("span", `pill${shown === "disabled" || shown === "inactive" ? " is-off" : ""}`, stateLabel(shown));
    meta.append(el("span", "mut", metaLine(r)), " ", pill);
    out.push(meta);
    if (r.kind !== "mcp" && r.summary) out.push(el("p", "in-desc", r.summary.replace(/\s+/g, " ").trim()));

    // Agents: logos only, faded where it is off; + adds it to another agent.
    const installed = r.readers.length ? r.readers : identities(r);
    const absent = [...new Set(r.clients.map(normalizedClient).filter((c) => c && !detected[c]))];
    const off = offOf(r);
    if (installed.length + absent.length) {
      const agents = el("p", "in-agents");
      installed.forEach((c) => agents.append(logo(c, off.includes(c), 18)));
      absent.forEach((c) => { const a = logo(c, true, 18); a.title = `${clientLabel(c)} · not installed`; agents.append(a); });
      if (r.kind === "skill") {
        const add = el("span", "in-add", "+");
        add.title = "Add to agent…";
        agents.append(add);
      }
      out.push(agents);
      const offInstalled = installed.filter((c) => off.includes(c));
      if (offInstalled.length && offInstalled.length < installed.length) {
        out.push(el("p", "in-off", `Off in ${offInstalled.map(clientLabel).join(", ")}`));
      }
    }

    const parts = r.kind === "plugin" ? pluginParts(r) : [];
    const copiesBadge = r.kind === "skill" && r.copyCount > 1
      ? el("span", `in-badge${r.drift !== "none" ? " warn" : ""}`,
        `${r.drift !== "none" ? "⚠ " : ""}${r.copyCount} copies ${r.drift !== "none" ? "differ" : "(same)"}`)
      : "";
    const parent = pluginOf(r);
    let location = "";
    if (r.path) {
      const locs = r.locations.length ? r.locations.slice() : [{ path: r.path, isSymlink: r.isSymlink }];
      const linked = locs.length > 1 && r.duplicateKind !== "copy";
      locs.sort((a, b) => (a.isSymlink ? 1 : 0) - (b.isSymlink ? 1 : 0));
      location = el("ul", "in-paths");
      locs.forEach((l) => {
        const li = marked("li", l.isSymlink && linked ? "is-link" : null, (l.isSymlink && linked ? "↳ " : "") + l.path, state.query);
        if (l.isSymlink) li.append(el("span", "mut", " link"));
        location.append(li);
      });
    }
    out.push(fields([
      ["Endpoint", r.kind === "mcp" ? r.endpoint : ""],
      ["Env keys", r.environmentKeys.join(", ")],
      ["Warning", r.hasSecretRisk ? "A literal secret is written in this config (value hidden). Move it to an environment variable." : "", "warn"],
      ["Contents", r.kind === "plugin" ? (parts.length ? parts.join(" · ") : "Nothing found in this plugin") : ""],
      ["Source", sourceLine(r)],
      ["Part of", parent ? chip(parent) : ""],
      ["Context", r.kind === "skill" && r.alwaysOnTokens >= 0 ? `~${tokenCount(r.alwaysOnTokens)} tokens always loaded · ~${tokenCount(r.fullTokens)} when used` : ""],
      ["Copies", copiesBadge],
      ["Location", location],
    ]));
    if (r.kind === "plugin") {
      const children = pluginChildren(r);
      if (children.length) { const flow = el("p", "in-flow"); children.forEach((c) => flow.append(chip(c))); out.push(flow); }
    }
    inspector.replaceChildren(...out.filter(Boolean));
    inspector.scrollTop = 0;
  }

  // ── Selection ──
  let shown = null;
  const placeCursor = () => {
    const row = rowsEls[state.selected];
    if (!row) { cursor.style.height = "0px"; return; }
    cursor.style.transform = `translateY(${row.offsetTop}px)`;
    cursor.style.height = `${row.offsetHeight}px`;
  };
  // Scroll inside the list only; never move the page.
  const keepInView = (row, instant) => {
    const prev = row.previousElementSibling;
    const top = prev?.classList.contains("group") ? prev.offsetTop : row.offsetTop;
    const bottom = row.offsetTop + row.offsetHeight;
    let next = null;
    if (top < list.scrollTop) next = top - 6;
    else if (bottom > list.scrollTop + list.clientHeight) next = bottom - list.clientHeight + 8;
    if (next !== null) list.scrollTo({ top: next, behavior: instant || reduceMotion.matches ? "auto" : "smooth" });
  };

  function select(index, { force = false, instant = false, keepScroll = false } = {}) {
    const { visible } = current;
    if (!visible.length) { list.removeAttribute("aria-activedescendant"); shown = null; return; }
    const next = Math.max(0, Math.min(index, visible.length - 1));
    if (next === state.selected && !force) return;
    rowsEls[state.selected]?.classList.remove("is-sel");
    rowsEls[state.selected]?.setAttribute("aria-selected", "false");
    state.selected = next;
    rowsEls.forEach((row, i) => { row.classList.toggle("is-sel", i === next); row.setAttribute("aria-selected", String(i === next)); });
    list.setAttribute("aria-activedescendant", rowsEls[next].id);
    if (instant) { cursor.style.transition = "none"; placeCursor(); cursor.offsetHeight; cursor.style.transition = ""; }
    else placeCursor();
    if (!keepScroll) keepInView(rowsEls[next], instant);
    renderFoot();
    const record = visible[next];
    if (record === shown) return;
    shown = record;
    // Exit faster than enter: 110ms out, 200ms in.
    if (instant || reduceMotion.matches || !inspector.animate) { fillInspector(record); return; }
    inspector.getAnimations().forEach((a) => a.cancel());
    const out = inspector.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 110, easing: EASE_OUT, fill: "forwards" });
    out.finished.then(() => {
      fillInspector(shown);
      inspector.animate([{ opacity: 0, transform: "translateY(4px)" }, { opacity: 1, transform: "none" }], { duration: 200, easing: EASE_OUT });
      out.cancel();
    }, () => {});
  }

  // ── Actions (Panel.qml) ──
  function setKind(kind) { state.kind = kind; state.selected = 0; list.scrollTop = 0; render(); }
  function cycleKind(step) {
    const i = KINDS.findIndex((k) => k.id === state.kind);
    setKind(KINDS[(i + step + KINDS.length) % KINDS.length].id);
    if (kindList.contains(document.activeElement)) kindTabs[KINDS.findIndex((k) => k.id === state.kind)].focus();
  }
  function setOwner(owner) { state.owner = owner; state.selected = 0; list.scrollTop = 0; render(); }
  // o: owner tabs that have records here, plus Yours and All.
  function cycleOwner() {
    const modes = ownerChoices.map((o) => o.id).filter((id) => id === "mine" || id === "all" || (current.ownerCounts[id] || 0) > 0);
    setOwner(modes[(modes.indexOf(state.owner) + 1) % modes.length]);
  }
  function setQuery(q) { state.query = q; state.selected = 0; list.scrollTop = 0; render(); }
  function clearSearch() { search.value = ""; setQuery(""); }
  function clearFilters() { search.value = ""; state.query = ""; setOwner("all"); }
  function reveal(target) {
    if (!target) return;
    state.kind = target.kind;
    if (!ownerMatches(target, state.owner)) state.owner = target.owner === "inactive" ? "inactive" : "all";
    if (!matches(target, state.query.trim().toLowerCase())) { search.value = ""; state.query = ""; }
    list.scrollTop = 0;
    render();
    select(current.visible.indexOf(target), { force: true });
  }

  // ── Input ──
  search.addEventListener("input", () => setQuery(search.value));
  search.addEventListener("keydown", (event) => {
    if (event.key === "Escape") {
      event.preventDefault();
      if (search.value) clearSearch();
      list.focus();
    } else if (event.key === "Enter" || event.key === "ArrowDown") {
      event.preventDefault();
      list.focus();
    }
  });
  list.addEventListener("click", (event) => {
    const row = event.target.closest(".row");
    if (row) select(Number(row.dataset.index));
  });
  // Keys work only while focus is inside the panel; the page keeps its own.
  panel.addEventListener("keydown", (event) => {
    if (event.target === search || event.defaultPrevented || event.ctrlKey || event.metaKey || event.altKey) return;
    // Inside the open ⋯ menu: arrows move between entries, Esc and Tab close it.
    if (menu && event.target.closest?.(".in-menu")) {
      const items = [...menu.querySelectorAll("button")];
      const at = items.indexOf(event.target);
      if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        event.preventDefault();
        items[(at + (event.key === "ArrowDown" ? 1 : items.length - 1)) % items.length].focus();
      } else if (event.key === "Escape") { event.preventDefault(); closeMenu(true); }
      else if (event.key === "Tab") closeMenu();
      return;
    }
    const onButton = event.target.closest?.("button");
    let handled = true;
    switch (event.key) {
      case "ArrowDown": case "j": select(state.selected + 1); break;
      case "ArrowUp": case "k": select(state.selected - 1); break;
      case "Home": select(0); break;
      case "End": select(current.visible.length - 1); break;
      case "ArrowRight": cycleKind(1); break;
      case "ArrowLeft": cycleKind(-1); break;
      case "/": search.focus(); search.select(); break;
      case "o": case "O": cycleOwner(); break;
      case "x": case "X": clearFilters(); break;
      case "p": case "P": reveal(pluginOf(current.visible[state.selected])); break;
      case ".": { const more = inspector.querySelector(".in-more"); if (more) openMenu(current.visible[state.selected], more); break; }
      case "Escape":
        if (menu) closeMenu(true);
        else if (state.query || state.owner !== "all") clearFilters();
        else handled = false;
        break;
      default: handled = false;
    }
    if (handled && !(onButton && (event.key === "Enter" || event.key === " "))) event.preventDefault();
  });

  render();
  new ResizeObserver(placeCursor).observe(list);
  document.fonts?.ready.then(placeCursor);

  // ── Auto-cycle for passive visitors ──
  // First move after the entrance settles, then a calm pace. Pauses on hover,
  // offscreen, and in hidden tabs; never runs under reduced motion; stops for
  // good once someone clicks or focuses inside the panel.
  let engaged = false;
  let hovered = false;
  let onScreen = true;
  let timer;
  const canRun = () => !engaged && !reduceMotion.matches && !hovered && onScreen && !document.hidden;
  const schedule = (delay = 3200) => {
    clearTimeout(timer);
    if (canRun()) timer = setTimeout(() => {
      select((state.selected + 1) % current.visible.length, { keepScroll: false });
      schedule();
    }, delay);
  };
  const engage = () => {
    if (engaged) return;
    engaged = true;
    clearTimeout(timer);
    panel.classList.add("is-engaged");
  };
  panel.addEventListener("pointerdown", engage);
  panel.addEventListener("focusin", engage);
  panel.addEventListener("pointerenter", () => { hovered = true; clearTimeout(timer); });
  panel.addEventListener("pointerleave", () => { hovered = false; schedule(); });
  document.addEventListener("visibilitychange", () => schedule());
  reduceMotion.addEventListener?.("change", () => schedule());
  if ("IntersectionObserver" in window) {
    new IntersectionObserver(([entry]) => { onScreen = entry.isIntersecting; schedule(); }).observe(panel);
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
