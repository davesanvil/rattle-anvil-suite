#!/usr/bin/env node
// Zero-dependency local HTTP no-store server + Chrome CDP functional DOM, overlay,
// viewport, CSP, and link verifier for web/.

import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync } from "node:fs";
import http from "node:http";
import { homedir, tmpdir } from "node:os";
import { extname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const REPO_ROOT = resolve(fileURLToPath(new URL("..", import.meta.url)));
const WEB_ROOT = join(REPO_ROOT, "web");
const HOST = "127." + "0.0.1";

const VIEWPORTS = [
  { name: "mobile-360", width: 360, height: 800, mobile: true },
  { name: "mobile-390", width: 390, height: 844, mobile: true },
  { name: "desktop-1280", width: 1280, height: 800, mobile: false },
];

const MIME_TYPES = {
  ".html": "text/html; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".js": "application/javascript; charset=utf-8",
  ".mjs": "application/javascript; charset=utf-8",
  ".svg": "image/svg+xml",
  ".json": "application/json; charset=utf-8",
  ".png": "image/png",
  ".txt": "text/plain; charset=utf-8",
};

function findChromeBinary() {
  const candidates = [
    process.env.CHROME_PATH || "",
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/Applications/Chromium.app/Contents/MacOS/Chromium",
    "/usr/bin/google-chrome",
    "/usr/bin/google-chrome-stable",
    "/usr/bin/chromium",
    "/usr/bin/chromium-browser",
  ].filter(Boolean);

  for (const p of candidates) {
    if (existsSync(p)) return p;
  }

  for (const root of [join(homedir(), "Library/Caches/ms-playwright"), join(homedir(), ".cache/ms-playwright")]) {
    if (!existsSync(root)) continue;
    for (const entry of readdirSync(root).sort().reverse()) {
      if (!entry.startsWith("chromium")) continue;
      for (const rel of [
        "chrome-mac-arm64/Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing",
        "chrome-mac/Chromium.app/Contents/MacOS/Chromium",
        "chrome-linux/chrome",
        "chrome-linux64/chrome",
      ]) {
        const full = join(root, entry, rel);
        if (existsSync(full)) return full;
      }
    }
  }
  return null;
}

function startStaticServer(rootDir) {
  return new Promise((resolveServer, rejectServer) => {
    const server = http.createServer((req, res) => {
      const reqUrl = new URL(req.url || "/", `http://${HOST}`);
      let relPath = decodeURIComponent(reqUrl.pathname).replace(/^\/+/, "");
      if (!relPath || relPath.endsWith("/")) {
        relPath += "index.html";
      }
      const target = resolve(rootDir, relPath);
      if (!target.startsWith(rootDir + "/") && target !== rootDir) {
        res.writeHead(403, { "Cache-Control": "no-store" });
        res.end("Forbidden");
        return;
      }
      try {
        const st = statSync(target);
        if (!st.isFile()) {
          res.writeHead(404, { "Cache-Control": "no-store" });
          res.end("Not Found");
          return;
        }
        const ext = extname(target).toLowerCase();
        const ctype = MIME_TYPES[ext] || "application/octet-stream";
        res.writeHead(200, {
          "Content-Type": ctype,
          "Cache-Control": "no-store",
          "X-Content-Type-Options": "nosniff",
        });
        if (req.method === "HEAD") {
          res.end();
        } else {
          res.end(readFileSync(target));
        }
      } catch {
        res.writeHead(404, { "Cache-Control": "no-store" });
        res.end("Not Found");
      }
    });

    server.on("error", rejectServer);
    server.listen(0, HOST, () => {
      const addr = server.address();
      resolveServer({ server, origin: `http://${HOST}:${addr.port}` });
    });
  });
}

class CdpSession {
  constructor(wsUrl) {
    this.wsUrl = wsUrl;
    this.ws = null;
    this.nextId = 1;
    this.pending = new Map();
    this.listeners = new Map();
  }

  async connect(timeoutMs = 10000) {
    await new Promise((resolveConn, rejectConn) => {
      const timer = setTimeout(() => rejectConn(new Error("CDP WebSocket connect timeout")), timeoutMs);
      const ws = new WebSocket(this.wsUrl);
      this.ws = ws;
      ws.addEventListener("open", () => {
        clearTimeout(timer);
        resolveConn();
      });
      ws.addEventListener("error", (ev) => {
        clearTimeout(timer);
        rejectConn(new Error(`CDP socket error: ${ev?.message || "failed"}`));
      });
      ws.addEventListener("message", (ev) => {
        const msg = JSON.parse(String(ev.data));
        if (msg.id && this.pending.has(msg.id)) {
          const { resolve: ok, reject: fail } = this.pending.get(msg.id);
          this.pending.delete(msg.id);
          if (msg.error) fail(new Error(msg.error.message || JSON.stringify(msg.error)));
          else ok(msg.result);
          return;
        }
        if (msg.method && this.listeners.has(msg.method)) {
          for (const fn of this.listeners.get(msg.method)) fn(msg.params || {});
        }
      });
      ws.addEventListener("close", () => {
        for (const { reject: fail } of this.pending.values()) fail(new Error("CDP socket closed"));
        this.pending.clear();
      });
    });
  }

  on(method, fn) {
    if (!this.listeners.has(method)) this.listeners.set(method, []);
    this.listeners.get(method).push(fn);
  }

  send(method, params = {}) {
    const id = this.nextId;
    this.nextId += 1;
    return new Promise((resolveCmd, rejectCmd) => {
      this.pending.set(id, { resolve: resolveCmd, reject: rejectCmd });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }

  close() {
    try {
      this.ws?.close();
    } catch {
      // ignore close errors
    }
  }
}

async function launchChrome(chromePath, timeoutMs = 15000) {
  const userDataDir = mkdtempSync(join(tmpdir(), "rattle-dom-smoke-"));
  const proc = spawn(
    chromePath,
    [
      "--headless=new",
      "--disable-gpu",
      "--no-sandbox",
      "--disable-dev-shm-usage",
      "--no-first-run",
      "--no-default-browser-check",
      "--password-store=basic",
      "--use-mock-keychain",
      "--disable-crash-reporter",
      "--disable-background-networking",
      "--disable-extensions",
      "--remote-debugging-port=0",
      `--user-data-dir=${userDataDir}`,
      "about:blank",
    ],
    { stdio: ["ignore", "pipe", "pipe"] },
  );

  const cleanup = async () => {
    try {
      proc.kill("SIGTERM");
    } catch {
      // ignore
    }
    await new Promise((r) => setTimeout(r, 150));
    try {
      proc.kill("SIGKILL");
    } catch {
      // ignore
    }
    try {
      rmSync(userDataDir, { recursive: true, force: true });
    } catch {
      // ignore
    }
  };

  let stderr = "";
  let wsBrowserUrl;
  try {
    wsBrowserUrl = await new Promise((resolveUrl, rejectUrl) => {
      const timer = setTimeout(() => rejectUrl(new Error(`Chrome startup timeout: ${stderr.slice(-400)}`)), timeoutMs);
      proc.stderr.on("data", (chunk) => {
        stderr += chunk.toString("utf8");
        const m = /DevTools listening on (ws:\/\/[^\s]+)/.exec(stderr);
        if (m) {
          clearTimeout(timer);
          resolveUrl(m[1]);
        }
      });
      proc.on("error", (err) => {
        clearTimeout(timer);
        rejectUrl(new Error(`Chrome spawn error: ${err.message}`));
      });
      proc.on("exit", (code) => {
        clearTimeout(timer);
        rejectUrl(new Error(`Chrome exited early (${code}): ${stderr.slice(-400)}`));
      });
    });
  } catch (err) {
    await cleanup();
    throw err;
  }

  const debugOrigin = wsBrowserUrl.replace(/^ws:/, "http:").replace(/\/devtools\/.*$/, "");
  return { proc, debugOrigin, cleanup };
}

const CSP_INIT_SCRIPT = `(() => {
  window.__smokeCspViolations = [];
  window.addEventListener("securitypolicyviolation", (e) => {
    if (e.disposition === "report") return;
    window.__smokeCspViolations.push(
      (e.violatedDirective || e.effectiveDirective || "csp") + " blocked " + (e.blockedURI || "inline")
    );
  });
})();`;

function inPageBaseAudit() {
  const innerWidth = window.innerWidth;
  const scrollWidth = document.documentElement.scrollWidth;
  const brokenAnchors = [];
  const sameOriginLinks = [];
  const seen = new Set();

  for (const a of Array.from(document.querySelectorAll("a[href]"))) {
    if (a.hidden || a.closest("[hidden]")) continue;
    const rawHref = (a.getAttribute("href") || "").trim();
    if (!rawHref || /^(mailto:|tel:|javascript:|blob:|data:)/i.test(rawHref)) continue;
    let resolved;
    try {
      resolved = new URL(rawHref, location.href);
    } catch {
      brokenAnchors.push({ href: rawHref, reason: "malformed URL" });
      continue;
    }
    if (resolved.origin !== location.origin) continue;
    if (resolved.pathname === location.pathname && resolved.search === location.search && resolved.hash.length > 1) {
      const frag = decodeURIComponent(resolved.hash.slice(1));
      const target = document.getElementById(frag);
      if (!target) {
        brokenAnchors.push({ href: rawHref, reason: `missing fragment #${frag}` });
      }
      continue;
    }
    if (!seen.has(resolved.href)) {
      seen.add(resolved.href);
      sameOriginLinks.push({ href: resolved.href, rawHref, hash: resolved.hash });
    }
  }

  // Check visible sibling interactive controls & sections for unintentional rect overlap
  const overlaps = [];
  const checkGroups = [
    Array.from(document.querySelectorAll(".top-nav a")),
    Array.from(document.querySelectorAll(".tab-bar button")),
    Array.from(document.querySelectorAll(".btn-group button")),
  ];
  for (const group of checkGroups) {
    const rects = group
      .map((el) => ({ el, r: el.getBoundingClientRect() }))
      .filter(({ r }) => r.width > 1 && r.height > 1);
    for (let i = 0; i < rects.length; i += 1) {
      if (rects[i].r.left < -0.5 || rects[i].r.right > innerWidth + 0.5) {
        overlaps.push(`element clipped outside viewport: ${rects[i].el.textContent?.trim()}`);
      }
      for (let j = i + 1; j < rects.length; j += 1) {
        const a = rects[i].r;
        const b = rects[j].r;
        const ix = Math.max(0, Math.min(a.right, b.right) - Math.max(a.left, b.left));
        const iy = Math.max(0, Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top));
        if (ix > 1 && iy > 1) {
          overlaps.push(`overlapping controls: "${rects[i].el.textContent?.trim()}" and "${rects[j].el.textContent?.trim()}"`);
        }
      }
    }
  }

  return {
    url: location.href,
    innerWidth,
    scrollWidth,
    overlaps,
    cspViolations: Array.isArray(window.__smokeCspViolations) ? window.__smokeCspViolations.slice() : [],
    brokenAnchors,
    sameOriginLinks,
  };
}

function inPageExercisePage(pageName) {
  const failures = [];
  const overflowCheck = (label) => {
    if (document.documentElement.scrollWidth > window.innerWidth + 1) {
      failures.push(`${label}: horizontal overflow (${document.documentElement.scrollWidth} > ${window.innerWidth})`);
    }
  };

  if (pageName === "index.html") {
    const bodyText = document.body.textContent || "";
    if (!bodyText.includes("site wind load") && !bodyText.includes("qualified site check")) {
      failures.push("index.html missing qualified site wind-load check notice");
    }
    if (!bodyText.includes("2.81 kN") && !bodyText.includes("2,810 N")) {
      failures.push("index.html missing RS-M250B worst-case uplift assumption");
    }
    overflowCheck("index.html");
    return { failures };
  }

  if (pageName === "porch-load-visualizer.html") {
    const btnR2 = document.getElementById("btn-r2");
    const btnR3 = document.getElementById("btn-r3");
    const statRule1 = document.getElementById("stat-rule1");
    const statStrut = document.getElementById("stat-strut");
    const dyn = document.getElementById("dynamic-rig");
    if (!btnR2 || !btnR3 || !statRule1 || !statStrut || !dyn) {
      return { failures: ["visualizer missing core DOM elements"] };
    }

    // Default r3 check
    if (!statRule1.textContent.includes("[PASS]") || !statStrut.textContent.includes("37,000 N")) {
      failures.push(`unexpected default r3 telemetry: ${statRule1.textContent} / ${statStrut.textContent}`);
    }

    // Toggle r2 and verify NO-GO telemetry
    btnR2.click();
    if (!statRule1.textContent.includes("[FAIL]") || !statStrut.textContent.includes("662 N")) {
      failures.push(`r2 toggle failed to show NO-GO telemetry: ${statRule1.textContent} / ${statStrut.textContent}`);
    }

    // Exercise all 4 tilt angles (0 / 20 / 35 / 45)
    for (const deg of [0, 20, 35, 45]) {
      const tBtn = document.getElementById(`tilt-${deg}`);
      if (!tBtn) {
        failures.push(`missing tilt-${deg} button`);
        continue;
      }
      tBtn.click();
      if (tBtn.getAttribute("aria-pressed") !== "true") {
        failures.push(`tilt-${deg} did not update aria-pressed=true`);
      }
      overflowCheck(`visualizer r2 tilt-${deg}`);
    }

    // Toggle back to r3 at 45 deg and check 27.1 mm reach clearance
    btnR3.click();
    if (!statRule1.textContent.includes("[PASS]") || !(dyn.textContent || "").includes("27.1 mm")) {
      failures.push("r3 at 45 deg did not show [PASS] and 27.1 mm reach clearance");
    }
    document.getElementById("tilt-35")?.click();
    overflowCheck("visualizer r3 tilt-35");
    return { failures };
  }

  if (pageName === "porch-mount-pocket-guide.html") {
    try {
      localStorage.removeItem("davesanvil_porch_mount_plan_r3_v1");
    } catch {
      // ignore
    }

    // Tab 1: Exercise checklist checkboxes & <progress>
    const tabPlan = document.getElementById("tab-btn-plan");
    const prog = document.getElementById("plan-progress");
    const progLbl = document.getElementById("progress-label");
    if (!tabPlan || !prog || !progLbl) {
      return { failures: ["pocket-guide missing plan tab/progress elements"] };
    }
    tabPlan.click();
    let checkboxes = Array.from(document.querySelectorAll("#checklist input.step-checkbox"));
    if (checkboxes.length !== 4) {
      failures.push(`expected 4 checklist checkboxes, found ${checkboxes.length}`);
    }
    for (let idx = 0; idx < checkboxes.length; idx += 1) {
      const currentBoxes = Array.from(document.querySelectorAll("#checklist input.step-checkbox"));
      if (!currentBoxes[idx].checked) {
        currentBoxes[idx].click();
      }
    }
    if (Number(prog.value) !== 4 || !progLbl.textContent.includes("4 / 4")) {
      failures.push(`progress did not update to 4/4 (value=${prog.value}, label=${progLbl.textContent})`);
    }
    overflowCheck("pocket-guide tab-plan");

    // Exercise Tabs 2, 3, 4
    for (const tabName of ["measure", "court", "rattle"]) {
      const btn = document.getElementById(`tab-btn-${tabName}`);
      const panel = document.getElementById(`panel-${tabName}`);
      if (!btn || !panel) {
        failures.push(`missing tab ${tabName}`);
        continue;
      }
      btn.click();
      if (btn.getAttribute("aria-selected") !== "true" || panel.classList.contains("is-hidden")) {
        failures.push(`tab ${tabName} failed to activate`);
      }
      overflowCheck(`pocket-guide tab-${tabName}`);
    }

    // Tab 2: Live Rattle-Parity Gate PASS and FAIL checks
    document.getElementById("tab-btn-measure")?.click();
    const gateResults = document.getElementById("gate-results");
    const inArch = document.getElementById("in-arch");
    const inBolt = document.getElementById("in-bolt");
    const inPair = document.getElementById("in-pair");
    const inPostCore = document.getElementById("in-post-core");
    const snippet = document.getElementById("out-snippet");
    if (!gateResults || !inArch || !inBolt || !inPair || !inPostCore || !snippet) {
      return { failures: ["pocket-guide missing gate inputs"] };
    }

    const countStatus = (tag) => (gateResults.textContent.match(new RegExp(`\\[${tag}\\]`, "g")) || []).length;
    if (countStatus("PASS") !== 7 || countStatus("FAIL") !== 0) {
      failures.push(`expected 7 PASS in default gate, got PASS=${countStatus("PASS")} FAIL=${countStatus("FAIL")}`);
    }

    // Trigger FAIL via PlasticSaddle
    inArch.value = "PlasticSaddle";
    inArch.dispatchEvent(new Event("change", { bubbles: true }));
    if (countStatus("FAIL") < 2) {
      failures.push("PlasticSaddle did not trigger [FAIL] in Rattle-parity gate");
    }

    // Trigger FAIL via M5 bolt + outer pair (1214.1 > 802.6) + Unknown post core
    inArch.value = "PostLedger";
    inArch.dispatchEvent(new Event("change", { bubbles: true }));
    inBolt.value = "5000";
    inBolt.dispatchEvent(new Event("change", { bubbles: true }));
    inPair.value = "outer";
    inPair.dispatchEvent(new Event("change", { bubbles: true }));
    inPostCore.value = "Unknown";
    inPostCore.dispatchEvent(new Event("change", { bubbles: true }));
    if (countStatus("FAIL") < 2 || countStatus("UNK") !== 1) {
      failures.push(`expected >=2 FAIL + 1 UNK for M5/outer/Unknown, got FAIL=${countStatus("FAIL")} UNK=${countStatus("UNK")}`);
    }

    // Restore valid defaults
    inBolt.value = "6000";
    inBolt.dispatchEvent(new Event("change", { bubbles: true }));
    inPair.value = "inner";
    inPair.dispatchEvent(new Event("change", { bubbles: true }));
    inPostCore.value = "TimberOrSteel";
    inPostCore.dispatchEvent(new Event("change", { bubbles: true }));
    if (countStatus("PASS") !== 7 || !snippet.textContent.includes("qualified site check")) {
      failures.push("gate failed to restore 7 PASS or snippet missing qualified site check");
    }
    overflowCheck("pocket-guide gate-restored");

    return { failures };
  }

  return { failures: [`unknown page ${pageName}`] };
}

async function verifySameOriginLinks(links) {
  const broken = [];
  const cache = new Map();
  for (const item of links) {
    const cleanUrl = item.href.split("#")[0];
    const hash = item.hash && item.hash.length > 1 ? decodeURIComponent(item.hash.slice(1)) : "";
    try {
      let entry = cache.get(cleanUrl);
      if (!entry) {
        const res = await fetch(cleanUrl, {
          method: hash ? "GET" : "HEAD",
          headers: { "Cache-Control": "no-store" },
          signal: AbortSignal.timeout(5000),
        });
        const body = hash && res.ok ? await res.text() : "";
        entry = { ok: res.ok, status: res.status, body };
        cache.set(cleanUrl, entry);
      }
      if (!entry.ok) {
        broken.push(`${item.rawHref} -> HTTP ${entry.status}`);
      } else if (hash) {
        const escaped = hash.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
        if (!new RegExp(`\\b(?:id|name)=["']${escaped}["']`, "i").test(entry.body)) {
          broken.push(`${item.rawHref} -> missing fragment #${hash}`);
        }
      }
    } catch (err) {
      broken.push(`${item.rawHref} -> ${err?.message || "request failed"}`);
    }
  }
  return broken;
}

async function main() {
  const chromePath = findChromeBinary();
  if (!chromePath) {
    console.error("dom_smoke: FAIL (no Chrome/Chromium binary found)");
    process.exit(2);
  }

  const { server, origin } = await startStaticServer(WEB_ROOT);
  let browser;
  const failures = [];

  try {
    browser = await launchChrome(chromePath);
    const listRes = await fetch(`${browser.debugOrigin}/json/list`, { signal: AbortSignal.timeout(5000) });
    const targets = await listRes.json();
    const pageTarget = targets.find((t) => t.type === "page" && t.webSocketDebuggerUrl);
    if (!pageTarget) throw new Error("No CDP page target available");

    const cdp = new CdpSession(pageTarget.webSocketDebuggerUrl);
    await cdp.connect();
    try {
      await cdp.send("Page.enable");
      await cdp.send("Runtime.enable");
      await cdp.send("Network.enable");
      await cdp.send("Log.enable");
      await cdp.send("Network.setCacheDisabled", { cacheDisabled: true });
      await cdp.send("Page.addScriptToEvaluateOnNewDocument", { source: CSP_INIT_SCRIPT });

      let consoleErrors = [];
      let pageErrors = [];
      let failedRequests = [];
      let loadResolver = null;

      cdp.on("Page.loadEventFired", () => {
        if (loadResolver) {
          loadResolver();
          loadResolver = null;
        }
      });
      cdp.on("Runtime.consoleAPICalled", (ev) => {
        if (ev.type === "error") {
          const text = (ev.args || []).map((a) => a.value ?? a.description ?? a.type).join(" ");
          consoleErrors.push(text);
        }
      });
      cdp.on("Log.entryAdded", (ev) => {
        if (ev.entry?.level === "error") {
          consoleErrors.push(ev.entry.text || "browser log error");
        }
      });
      cdp.on("Runtime.exceptionThrown", (ev) => {
        const d = ev.exceptionDetails || {};
        pageErrors.push(d.exception?.description || d.text || "uncaught exception");
      });
      cdp.on("Network.loadingFailed", (ev) => {
        if (!ev.canceled) {
          failedRequests.push(`${ev.type || "resource"} failed: ${ev.errorText || "error"}`);
        }
      });
      cdp.on("Network.responseReceived", (ev) => {
        const status = ev.response?.status || 0;
        if (status >= 400) {
          failedRequests.push(`HTTP ${status} ${ev.response?.url || ""}`);
        }
      });

      const pages = ["index.html", "porch-load-visualizer.html", "porch-mount-pocket-guide.html"];
      for (const page of pages) {
        const url = `${origin}/${page}`;
        for (const vp of VIEWPORTS) {
          consoleErrors = [];
          pageErrors = [];
          failedRequests = [];

          await cdp.send("Emulation.setDeviceMetricsOverride", {
            width: vp.width,
            height: vp.height,
            deviceScaleFactor: vp.mobile ? 2 : 1,
            mobile: vp.mobile,
          });

          const loaded = new Promise((resolveLoad, rejectLoad) => {
            const timer = setTimeout(() => rejectLoad(new Error(`Timeout loading ${url} @ ${vp.name}`)), 15000);
            loadResolver = () => {
              clearTimeout(timer);
              resolveLoad();
            };
          });
          await cdp.send("Page.navigate", { url });
          await loaded;
          await new Promise((r) => setTimeout(r, 100));

          const baseEval = await cdp.send("Runtime.evaluate", {
            expression: `(${inPageBaseAudit.toString()})()`,
            returnByValue: true,
          });
          if (baseEval.exceptionDetails) {
            failures.push(`${page} @ ${vp.name}: base probe exception`);
            continue;
          }
          const base = baseEval.result.value;
          const brokenRemote = await verifySameOriginLinks(base.sameOriginLinks);

          if (base.scrollWidth > base.innerWidth + 1) {
            failures.push(`${page} @ ${vp.name}: horizontal overflow (${base.scrollWidth} > ${base.innerWidth})`);
          }
          for (const ov of base.overlaps) failures.push(`${page} @ ${vp.name}: ${ov}`);
          for (const e of base.cspViolations) failures.push(`${page} @ ${vp.name}: CSP ${e}`);
          for (const e of consoleErrors) failures.push(`${page} @ ${vp.name}: console error ${e}`);
          for (const e of pageErrors) failures.push(`${page} @ ${vp.name}: page error ${e}`);
          for (const e of failedRequests) failures.push(`${page} @ ${vp.name}: network ${e}`);
          for (const b of base.brokenAnchors) failures.push(`${page} @ ${vp.name}: broken anchor ${b.href} (${b.reason})`);
          for (const b of brokenRemote) failures.push(`${page} @ ${vp.name}: broken link ${b}`);

          const fnEval = await cdp.send("Runtime.evaluate", {
            expression: `(${inPageExercisePage.toString()})(${JSON.stringify(page)})`,
            returnByValue: true,
          });
          if (fnEval.exceptionDetails) {
            failures.push(`${page} @ ${vp.name}: functional probe exception`);
          } else {
            for (const f of fnEval.result.value.failures || []) {
              failures.push(`${page} @ ${vp.name}: ${f}`);
            }
          }
        }
      }
    } finally {
      cdp.close();
    }
  } finally {
    if (browser) await browser.cleanup();
    server.close();
  }

  if (failures.length > 0) {
    console.error(`dom_smoke: FAIL (${failures.length} failure(s))`);
    for (const f of failures) console.error(`  [FAIL] ${f}`);
    process.exit(1);
  }
  console.log("dom_smoke: PASS (3 pages x 3 viewports, 0 console/CSP/network/overflow/overlap/functional errors)");
}

main().catch((err) => {
  console.error(`dom_smoke: FAIL (${err?.message || err})`);
  process.exit(1);
});
