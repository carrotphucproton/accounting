(function (root, factory) {
  if (typeof module === "object" && module.exports) {
    module.exports = factory();
  } else {
    root.AccountingState = factory();
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  const SECTIONS = ["files", "quality", "recon/new", "review", "history", "export"];

  function parseHash(hash) {
    const clean = String(hash || "").replace(/^#/, "") || "/projects";
    const [path, queryText = ""] = clean.split("?");
    const query = {};
    for (const part of queryText.split("&")) {
      if (!part) continue;
      const [key, value = ""] = part.split("=");
      query[decodeURIComponent(key)] = decodeURIComponent(value);
    }
    const pieces = path.split("/").filter(Boolean);
    if (pieces.length === 0 || pieces[0] === "projects") {
      return { page: "projects", project: null, runId: null, query };
    }
    if (pieces[0] === "p" && pieces[1]) {
      const project = decodeURIComponent(pieces[1]);
      const rest = pieces.slice(2).join("/");
      if (rest.startsWith("recon/") && rest.length > "recon/".length) {
        return { page: "recon-run", project, runId: rest.slice(6), query };
      }
      if (SECTIONS.includes(rest)) {
        return { page: rest, project, runId: query.run || null, query };
      }
      return { page: "files", project, runId: null, query };
    }
    return { page: "projects", project: null, runId: null, query };
  }

  function projectHash(project, section, query) {
    const base = `#/p/${encodeURIComponent(project)}/${section}`;
    const pairs = Object.entries(query || {})
      .filter(([, value]) => value !== undefined && value !== null && value !== "")
      .map(([key, value]) => `${encodeURIComponent(key)}=${encodeURIComponent(value)}`);
    return pairs.length ? `${base}?${pairs.join("&")}` : base;
  }

  function queryKey(page, params, revision) {
    const sorted = Object.entries(params || {})
      .sort(([a], [b]) => a.localeCompare(b))
      .map(([key, value]) => `${key}=${value}`)
      .join("&");
    return `${page}|rev=${revision ?? "na"}|${sorted}`;
  }

  function outcomeLabel(outcome) {
    const labels = {
      matched: "Đã khớp",
      group_matched: "Khớp nhóm",
      pending_review: "Chờ duyệt",
      conflict: "Xung đột",
      ambiguous: "Mơ hồ",
      potential: "Tiềm năng",
      unmatched: "Chưa khớp",
      invalid: "Không hợp lệ",
      excluded: "Đã loại",
    };
    return labels[outcome] || outcome || "";
  }

  function outcomeTone(outcome) {
    if (outcome === "matched" || outcome === "group_matched") return "ok";
    if (outcome === "conflict" || outcome === "invalid") return "danger";
    if (outcome === "pending_review" || outcome === "ambiguous" || outcome === "potential") return "warn";
    return "muted";
  }

  function canBulkConfirm(outcome) {
    return outcome === "matched" || outcome === "unmatched" || outcome === "excluded";
  }

  function shouldAvoidDefaultConfirm(outcome) {
    return ["ambiguous", "potential", "pending_review", "conflict"].includes(outcome);
  }

  function formatCount(value) {
    const text = value === undefined || value === null ? "0" : String(value);
    return text.replace(/\B(?=(\d{3})+(?!\d))/g, ".");
  }

  function mergeOutcomeCounts(summary) {
    const keys = new Set([
      ...Object.keys(summary.outcomesA || {}),
      ...Object.keys(summary.outcomesB || {}),
    ]);
    return [...keys].sort().map((key) => ({
      outcome: key,
      label: outcomeLabel(key),
      tone: outcomeTone(key),
      a: summary.outcomesA?.[key] || "0",
      b: summary.outcomesB?.[key] || "0",
    }));
  }

  return {
    parseHash,
    projectHash,
    queryKey,
    outcomeLabel,
    outcomeTone,
    canBulkConfirm,
    shouldAvoidDefaultConfirm,
    formatCount,
    mergeOutcomeCounts,
  };
});
