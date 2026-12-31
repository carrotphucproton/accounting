const S = window.AccountingState;
const invoke = window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke;

const app = {
  project: null,
  route: null,
  datasets: [],
  exportPlan: null,
  exportTicket: null,
  exportManifest: null,
  backupTicket: null,
  backupName: "",
  files: { tickets: [], sources: [], selectedSheet: null, preview: null, proposals: null, proposal: null, datasetPreview: null },
  quality: null,
  reconDraft: null,
  reconSummary: null,
  reconRows: null,
  reconOutcome: "",
  reconOffset: 0,
  review: { side: "a", outcome: "pending_review", selection: {} },
  taskCounter: 0,
};

const viewEl = document.getElementById("view");
const dialog = document.getElementById("error-dialog");

function esc(value) {
  return String(value ?? "")
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
}

function badge(outcome) {
  return `<span class="badge ${S.outcomeTone(outcome)}">${esc(S.outcomeLabel(outcome))}</span>`;
}

async function api(cmd, args) {
  if (!invoke) throw { code: "INT-9000", messageKey: "error.desktop.unavailable" };
  try {
    return await invoke(cmd, args || {});
  } catch (error) {
    if (typeof error === "object" && error) throw error;
    throw { code: "INT-9000", messageKey: String(error) };
  }
}

function showError(error) {
  const code = error && error.code ? error.code : "INT-9000";
  const messageKey = error && error.messageKey ? error.messageKey : "error.internal";
  document.getElementById("error-code").textContent = code;
  document.getElementById("error-message").textContent = `${messageKey}${error && error.action ? ` — ${error.action}` : ""}`;
  if (typeof dialog.showModal === "function") {
    if (!dialog.open) dialog.showModal();
  } else {
    alert(`${code}: ${messageKey}`);
  }
}

function addTask(label, status) {
  const tray = document.getElementById("task-tray");
  const id = `task-${++app.taskCounter}`;
  const item = document.createElement("div");
  item.className = "task-item";
  item.id = id;
  item.textContent = `${label} — ${status}`;
  tray.appendChild(item);
  document.getElementById("task-summary").textContent = `${label}: ${status}`;
  if (status !== "running") {
    setTimeout(() => item.remove(), 4000);
  }
  return id;
}

function finishTask(id, label, ok, message) {
  const item = document.getElementById(id);
  if (item) {
    item.textContent = `${label} — ${ok ? "xong" : "lỗi"}${message ? `: ${message}` : ""}`;
    setTimeout(() => item.remove(), 4000);
  }
  document.getElementById("task-summary").textContent = `${label}: ${ok ? "xong" : "lỗi"}`;
}

async function runTask(label, fn) {
  const id = addTask(label, "running");
  try {
    const result = await fn();
    finishTask(id, label, true, "");
    return result;
  } catch (error) {
    finishTask(id, label, false, error && error.code ? error.code : "error");
    showError(error);
    return null;
  }
}

function setTitle(title) {
  document.getElementById("page-title").textContent = title;
}

function renderNav() {
  const nav = document.getElementById("nav");
  const badgeEl = document.getElementById("project-badge");
  const backupBtn = document.getElementById("backup-project");
  badgeEl.textContent = app.project ? `Project: ${app.project}` : "Chưa mở project";
  backupBtn.disabled = !app.project;
  if (!app.project) {
    nav.innerHTML = `<a href="#/projects" class="${app.route && app.route.page === "projects" ? "active" : ""}">Projects</a>`;
    return;
  }
  const items = [
    ["files", "Tệp & nhập liệu"],
    ["quality", "Chất lượng dữ liệu"],
    ["recon/new", "Đối chiếu mới"],
    ["review", "Duyệt kết quả"],
    ["history", "Lịch sử"],
    ["export", "Xuất kết quả"],
  ];
  nav.innerHTML = `<a href="#/projects">Projects</a>` + items
    .map(([section, label]) => {
      const active = app.route && (app.route.page === section || (section === "recon/new" && app.route.page === "recon-run"));
      return `<a href="${S.projectHash(app.project, section)}" class="${active ? "active" : ""}">${esc(label)}</a>`;
    })
    .join("");
}

async function ensureProject(name) {
  if (app.project === name) return;
  const info = await api("project_open", { input: { name } });
  app.project = info.name;
  app.datasets = [];
}

function loadingView(text) {
  viewEl.innerHTML = `<div class="card"><h2>Đang tải</h2><div class="muted">${esc(text || "Đang tải dữ liệu…")}</div></div>`;
}

async function renderProjects() {
  app.project = null;
  app.openedRun = null;
  setTitle("Projects");
  renderNav();
  loadingView();
  const list = await runTask("Tải danh sách project", () => api("project_list"));
  if (!list) return;
  const names = list.map((item) => item.name);
  viewEl.innerHTML = `
    <div class="card">
      <h2>Tạo hoặc mở project</h2>
      <form id="project-form" class="row">
        <input id="project-name" placeholder="Tên project (chữ, số, _ hoặc -)" value="demo" />
        <button class="primary" type="submit" data-action="create-project">Tạo project</button>
        <span class="muted small">Dữ liệu chỉ nằm trên máy này.</span>
      </form>
      <p id="project-form-status" class="muted small"></p>
    </div>
    <div class="card">
      <h2>Project đã có</h2>
      ${names.length ? `<div class="pill-list">${names.map((name) => `<button data-action="open-project" data-name="${esc(name)}">Mở ${esc(name)}</button>`).join("")}</div>` : `<p class="muted">Chưa có project nào. Hãy tạo project đầu tiên.</p>`}
    </div>
    <div class="card">
      <h2>Khôi phục bản sao lưu</h2>
      <div class="row">
        <input id="restore-name" placeholder="Tên project khôi phục" />
        <button data-action="pick-backup">Chọn tệp backup .zip</button>
        <span id="restore-file" class="muted small">${esc(app.backupName || "Chưa chọn tệp")}</span>
        <button class="primary" data-action="restore-project" ${app.backupTicket ? "" : "disabled"}>Khôi phục</button>
      </div>
    </div>`;
}

async function filesView() {
  setTitle("Tệp & nhập liệu");
  loadingView();
  const [sources, datasets] = await Promise.all([
    runTask("Tải nguồn", () => api("import_sources")),
    runTask("Tải dataset", () => api("dataset_list")),
  ]);
  if (!sources || !datasets) return;
  app.datasets = datasets;
  app.files.sources = sources;
  const sourceHtml = sources.length
    ? sources.map((source) => `
        <div class="side-panel">
          <div class="row between">
            <strong>${esc(source.name)}</strong>
            <span class="muted small">${esc(source.sha256.slice(0, 12))}…</span>
          </div>
          <div class="pill-list" style="margin-top:8px">
            ${source.sheets.map((sheet) => {
              const failed = sheet.status !== "ok";
              const warn = sheet.warnings && sheet.warnings.length ? ` · 【Cảnh báo: ${esc(sheet.warnings.join(", "))}】` : "";
              const err = sheet.errorCode ? ` · 【Lỗi: ${esc(sheet.errorCode)}】` : "";
              return `<button data-action="open-sheet" data-source="${esc(source.sourceId)}" data-sheet="${esc(sheet.sheetId)}" ${failed ? "disabled" : ""}>${esc(sheet.name)} (${esc(sheet.status)}, ${esc(sheet.cells)} ô)${warn}${err}</button>`;
            }).join("")}
          </div>
        </div>`).join("")
    : `<div class="banner">Chưa import tệp nào. Hãy chọn tệp Excel để bắt đầu.</div>`;

  const previewHtml = renderPreviewSection();
  const datasetHtml = datasets.length
    ? `<div class="table-wrap"><table><thead><tr><th>Dataset</th><th>Revision</th><th>Dòng</th><th></th></tr></thead><tbody>
        ${datasets.map((d) => `<tr><td><code>${esc(d.id)}</code></td><td>${esc(d.headRevision)}</td><td>${esc(S.formatCount(d.rowCount))}</td><td><button data-action="dataset-preview" data-id="${esc(d.id)}" data-revision="${esc(d.headRevision)}">Xem trang</button></td></tr>`).join("")}
      </tbody></table></div>`
    : `<div class="banner">Chưa có dataset. Hãy preview một sheet, chọn cột và xác nhận.</div>`;
  const datasetPreview = app.files.datasetPreview
    ? `<div class="side-panel"><h3>Dataset preview</h3>${renderDatasetRows(app.files.datasetPreview)}</div>`
    : "";

  viewEl.innerHTML = `
    <div class="card">
      <div class="row">
        <button class="primary" data-action="pick-files">Chọn tệp Excel</button>
        <button data-action="start-import" ${app.files.tickets.length ? "" : "disabled"}>Bắt đầu nhập</button>
        <span id="ticket-status" class="muted small">${app.files.tickets.length ? `Đã chọn ${app.files.tickets.length} tệp` : "Chưa chọn tệp"}</span>
      </div>
    </div>
    <div class="card"><h2>Nguồn đã nhập</h2><div class="stack">${sourceHtml}</div></div>
    <div class="card"><h2>Xem trước và xác nhận bảng</h2>${previewHtml}</div>
    <div class="card"><h2>Dataset đã lưu</h2>${datasetHtml}${datasetPreview}</div>`;
}

function renderPreviewSection() {
  if (!app.files.selectedSheet) return `<div class="banner muted">Chọn một sheet ở mục Nguồn để xem trước.</div>`;
  const preview = app.files.preview;
  const proposal = app.files.proposal;
  let html = `<div class="muted small">Sheet đã chọn: ${esc(app.files.selectedSheet.name)}</div>`;
  if (preview) {
    html += renderRawCells(preview.items);
    const offset = Number(preview.offset || 0);
    const limit = Number(preview.limit || 50);
    const total = Number(preview.total || 0);
    html += `<div class="row" style="margin-top:8px">
      <button data-action="preview-page" data-offset="${Math.max(0, offset - limit)}" ${offset <= 0 ? "disabled" : ""}>Trang trước</button>
      <span class="muted small">Dòng ${offset + 1}–${Math.min(offset + limit, total)} / ${total} ô</span>
      <button data-action="preview-page" data-offset="${offset + limit}" ${offset + limit >= total ? "disabled" : ""}>Trang sau</button>
    </div>`;
  }
  if (proposal) {
    html += `<div class="side-panel" style="margin-top:12px">
      <h3>Đề xuất bảng</h3>
      <div class="row">
        <label>Dòng tiêu đề <input id="header-row" type="number" min="0" value="${esc(proposal.headerRow ?? proposal.header_row ?? 0)}" style="width:90px"></label>
        <span class="muted small">Vùng: ${esc(JSON.stringify(proposal.region ?? {}))}</span>
      </div>
      <div class="table-wrap" style="margin-top:8px"><table>
        <thead><tr><th>Cột nguồn</th><th>Tiêu đề</th><th>Kiểu logic</th></tr></thead>
        <tbody>
          ${proposal.columns.map((c) => `<tr>
            <td>${esc(c.source_col)}</td>
            <td>${esc(c.header)}</td>
            <td><select class="col-logical">
              ${["text", "code", "integer", "decimal", "money", "date", "datetime", "bool"].map((t) => `<option value="${t}" ${t === (c.logical || "text") ? "selected" : ""}>${t}</option>`).join("")}
            </select></td>
          </tr>`).join("")}
        </tbody>
      </table></div>
      <div class="row" style="margin-top:8px">
        <button class="primary" data-action="confirm-table">Xác nhận và lưu dataset</button>
        <span id="confirm-status" class="muted small"></span>
      </div>
    </div>`;
  }
  return html;
}

function renderRawCells(cells) {
  const rows = new Map();
  for (const cell of cells || []) {
    if (!rows.has(cell.row)) rows.set(cell.row, []);
    rows.get(cell.row).push(cell);
  }
  if (!rows.size) return `<div class="banner muted">Sheet không có ô dữ liệu.</div>`;
  return `<div class="table-wrap"><table><tbody>
    ${[...rows.entries()].sort((a, b) => a[0] - b[0]).map(([row, rowCells]) => `<tr><th>${row + 1}</th>${rowCells.sort((a, b) => a.col - b.col).map((cell) => `<td>${esc(cell.value)}</td>`).join("")}</tr>`).join("")}
  </tbody></table></div>`;
}

function renderDatasetRows(page) {
  if (!page || !page.items || !page.items.length) return `<div class="banner muted">Không có dòng dữ liệu.</div>`;
  const first = page.items[0];
  const headers = (first.values || []).map((_, i) => `Cột ${i + 1}`);
  return `<div class="table-wrap"><table><thead><tr><th>Row</th><th>Lớp</th>${headers.map((h) => `<th>${h}</th>`).join("")}</tr></thead><tbody>
    ${page.items.map((row) => `<tr><td>${esc(row.source_row)}</td><td>${esc(row.class)}</td>${(row.values || []).map((v) => `<td>${esc(JSON.stringify(v))}</td>`).join("")}</tr>`).join("")}
  </tbody></table></div>`;
}

async function qualityView() {
  setTitle("Chất lượng dữ liệu");
  const datasets = app.datasets.length ? app.datasets : await runTask("Tải dataset", () => api("dataset_list"));
  if (!datasets) return;
  app.datasets = datasets;
  let resultHtml = `<div class="banner muted">Chọn dataset và chạy kiểm tra chất lượng.</div>`;
  if (app.quality) {
    const { report, suggestions } = app.quality;
    const findings = report.findings || [];
    const rules = report.rules || [];
    resultHtml = `
      ${report.incomplete ? `<div class="banner warn">Một số rule chưa thể chạy đầy đủ (incomplete).</div>` : ""}
      <div class="grid-2">
        <div>
          <h3>Findings (${findings.length})</h3>
          ${findings.length ? `<div class="table-wrap"><table><thead><tr><th>Rule</th><th>Mức độ</th><th>Ô</th><th>Thông điệp</th></tr></thead><tbody>
            ${findings.map((f) => `<tr><td>${esc(f.rule)}</td><td><span class="badge warn">${esc(f.severity)}</span></td><td>${esc((f.cells || []).map((c) => `${c.column}:${c.row}`).join(", "))}</td><td>${esc(f.message_key)}</td></tr>`).join("")}
          </tbody></table></div>` : `<div class="banner ok">Không có finding.</div>`}
          <h3>Rule đã chạy</h3>
          <div class="table-wrap"><table><thead><tr><th>Rule</th><th>Trạng thái</th><th>Số finding</th></tr></thead><tbody>
            ${rules.map((r) => `<tr><td>${esc(r.rule)}</td><td>${esc(JSON.stringify(r.status))}</td><td>${esc(r.findings)}</td></tr>`).join("")}
          </tbody></table></div>
        </div>
        <div>
          <h3>Đề xuất sửa (${(suggestions || []).length})</h3>
          ${(suggestions || []).length ? `<div class="table-wrap"><table><thead><tr><th>Ô</th><th>Hiện tại</th><th>Đề xuất</th><th>Ghi chú</th></tr></thead><tbody>
            ${suggestions.map((s) => `<tr><td>${esc(s.cell ? `${s.cell.column}:${s.cell.row}` : "")}</td><td>${esc(JSON.stringify(s.current))}</td><td>${esc(JSON.stringify(s.proposed))}</td><td>${esc((s.evidence || []).join("; "))}</td></tr>`).join("")}
          </tbody></table></div>` : `<div class="banner muted">Không có đề xuất.</div>`}
          <p class="muted small">Đề xuất không tự động sửa dữ liệu; cần xác nhận qua luồng patch.</p>
        </div>
      </div>`;
  }
  viewEl.innerHTML = `
    <div class="card">
      <div class="row">
        <label>Dataset <select id="quality-dataset">${datasets.map((d) => `<option value="${esc(d.id)}">${esc(d.id)} (${esc(d.rowCount)} dòng)</option>`).join("")}</select></label>
        <button class="primary" data-action="quality-run" ${datasets.length ? "" : "disabled"}>Chạy kiểm tra</button>
      </div>
    </div>
    <div class="card">${resultHtml}</div>`;
}

function defaultReconDraft() {
  return {
    datasetA: "",
    datasetB: "",
    passes: [{ id: "p1", kind: "exact", identity: true, profile: "", keys: [{ a: "", b: "" }] }],
    compares: [{ a: "", b: "", tolerance: "0", toleranceDays: "0" }],
  };
}

function reconNewView() {
  setTitle("Đối chiếu mới");
  if (!app.reconDraft) app.reconDraft = defaultReconDraft();
  if (!app.reconDraft.datasetA && app.datasets[0]) app.reconDraft.datasetA = app.datasets[0].id;
  if (!app.reconDraft.datasetB && app.datasets[1]) app.reconDraft.datasetB = app.datasets[1].id;
  const draft = app.reconDraft;
  const options = (selected) => app.datasets.map((d) => `<option value="${esc(d.id)}" ${d.id === selected ? "selected" : ""}>${esc(d.id)} (${esc(d.rowCount)} dòng)</option>`).join("");
  viewEl.innerHTML = `
    <div class="card">
      <h2>Phía dữ liệu</h2>
      <div class="grid-2">
        <label class="field">Dataset A <select id="recon-a">${options(draft.datasetA)}</select></label>
        <label class="field">Dataset B <select id="recon-b">${options(draft.datasetB)}</select></label>
      </div>
    </div>
    <div class="card">
      <div class="row between"><h2>Pass đối chiếu</h2><button data-action="recon-add-pass">Thêm pass</button></div>
      <div class="stack">
        ${draft.passes.map((pass, pi) => `
          <div class="side-panel" data-pass="${pi}">
            <div class="field-grid">
              <label class="field">Id <input data-recon-pass="id" data-index="${pi}" value="${esc(pass.id)}"></label>
              <label class="field">Loại <select data-recon-pass="kind" data-index="${pi}">
                ${["exact", "composite", "normalized", "group"].map((k) => `<option value="${k}" ${k === pass.kind ? "selected" : ""}>${k}</option>`).join("")}
              </select></label>
              <label class="field">Profile <select data-recon-pass="profile" data-index="${pi}">
                <option value="">(mặc định)</option>
                ${["strict", "trim_case_nfc", "code_zero_strip"].map((p) => `<option value="${p}" ${p === pass.profile ? "selected" : ""}>${p}</option>`).join("")}
              </select></label>
              <label class="field">Identity <input type="checkbox" data-recon-pass="identity" data-index="${pi}" ${pass.identity ? "checked" : ""}></label>
            </div>
            <div class="stack" style="margin-top:8px">
              ${pass.keys.map((key, ki) => `<div class="row">
                <input placeholder="Cột A" data-recon-key="a" data-pass="${pi}" data-key="${ki}" value="${esc(key.a)}">
                <span>↔</span>
                <input placeholder="Cột B" data-recon-key="b" data-pass="${pi}" data-key="${ki}" value="${esc(key.b)}">
                <button class="secondary" data-action="recon-remove-key" data-pass="${pi}" data-key="${ki}">Bỏ key</button>
              </div>`).join("")}
              <div><button class="secondary" data-action="recon-add-key" data-pass="${pi}">Thêm key</button>
              <button class="danger" data-action="recon-remove-pass" data-pass="${pi}" ${draft.passes.length <= 1 ? "disabled" : ""}>Xóa pass</button></div>
            </div>
          </div>`).join("")}
      </div>
    </div>
    <div class="card">
      <div class="row between"><h2>So sánh giá trị</h2><button data-action="recon-add-compare">Thêm so sánh</button></div>
      <div class="stack">
        ${draft.compares.map((cmp, ci) => `<div class="field-grid">
          <label class="field">Cột A <input data-recon-compare="a" data-index="${ci}" value="${esc(cmp.a)}"></label>
          <label class="field">Cột B <input data-recon-compare="b" data-index="${ci}" value="${esc(cmp.b)}"></label>
          <label class="field">Tolerance <input data-recon-compare="tolerance" data-index="${ci}" value="${esc(cmp.tolerance)}"></label>
          <label class="field">ToleranceDays <input type="number" min="0" data-recon-compare="toleranceDays" data-index="${ci}" value="${esc(cmp.toleranceDays)}"></label>
        </div>`).join("")}
      </div>
    </div>
    <div class="card">
      <div class="row">
        <button data-action="recon-validate">Kiểm tra cấu hình</button>
        <button class="primary" data-action="recon-start">Bắt đầu đối chiếu</button>
        <span id="recon-status" class="muted small">Cấu hình sẽ được kiểm tra trước khi chạy.</span>
      </div>
    </div>`;
}

function collectReconConfig() {
  const draft = app.reconDraft;
  draft.datasetA = document.getElementById("recon-a").value;
  draft.datasetB = document.getElementById("recon-b").value;
  return {
    sideA: { dataset: draft.datasetA, revision: 0 },
    sideB: { dataset: draft.datasetB, revision: 0 },
    required: [],
    passes: draft.passes.map((p) => ({
      id: p.id,
      kind: p.kind,
      identity: p.identity,
      keys: p.keys.filter((k) => k.a || k.b).map((k) => ({ a: k.a, b: k.b })),
      profile: p.profile || null,
      autoConfirm: null,
    })),
    compare: draft.compares.filter((c) => c.a || c.b).map((c) => ({
      a: c.a,
      b: c.b,
      tolerance: c.tolerance || "0",
      toleranceDays: Number(c.toleranceDays || 0),
    })),
    group: null,
    fuzzy: null,
  };
}

async function renderReconRun(runId) {
  setTitle("Kết quả đối chiếu");
  if (!runId) {
    viewEl.innerHTML = `<div class="card"><div class="banner danger">Thiếu runId. Hãy chạy đối chiếu từ trang Đối chiếu mới.</div></div>`;
    return;
  }
  app.openedRun = runId;
  loadingView();
  const summary = await runTask("Tải tổng hợp", () => api("recon_summary", { input: { runId } }));
  if (!summary) return;
  app.reconSummary = summary;
  const side = app.review.side || "a";
  const outcome = app.reconOutcome;
  const page = await runTask("Tải kết quả", () => api("recon_page", {
    input: { runId, side, outcome: outcome || null, req: { offset: app.reconOffset || 0, limit: 50 } },
  }));
  if (!page) return;
  app.reconRows = page;
  const counts = S.mergeOutcomeCounts(summary);
  const tabs = [`<button class="${!outcome ? "active" : ""}" data-action="recon-outcome" data-outcome="">Tất cả</button>`]
    .concat(counts.map((row) => `<button class="${outcome === row.outcome ? "active" : ""}" data-action="recon-outcome" data-outcome="${esc(row.outcome)}">${esc(row.label)} (A: ${esc(row.a)} · B: ${esc(row.b)})</button>`))
    .join("");
  viewEl.innerHTML = `
    <div class="card">
      <div class="row between">
        <div><strong>Run:</strong> <code>${esc(runId)}</code> <span class="muted small">· Quyết định seq: ${esc(summary.decisionSeq)}</span></div>
        <a href="${S.projectHash(app.project, "review", { run: runId })}">Mở hàng đợi duyệt</a>
      </div>
      <div class="tabs" style="margin-top:10px">${tabs}</div>
      <div class="tabs" style="margin-top:8px">
        <button class="${side === "a" ? "active" : ""}" data-action="recon-side" data-side="a">Phía A</button>
        <button class="${side === "b" ? "active" : ""}" data-action="recon-side" data-side="b">Phía B</button>
      </div>
    </div>
    <div class="card">
      <div class="row between"><h2>Danh sách dòng</h2><span class="muted small">Tổng: ${esc(S.formatCount(page.total))} dòng</span></div>
      ${page.items.length ? `<div class="table-wrap"><table><thead><tr><th>Row</th><th>Kết quả</th>${(page.items[0].values || []).map((v) => `<th>${esc(v.header)}</th>`).join("")}</tr></thead><tbody>
        ${page.items.map((row) => `<tr><td>${esc(row.row)}</td><td>${badge(row.outcome)}</td>${row.values.map((v) => `<td>${esc(v.value)}</td>`).join("")}</tr>`).join("")}
      </tbody></table></div>` : `<div class="banner muted">Không có dòng cho bộ lọc này.</div>`}
      <div class="row" style="margin-top:8px">
        <button data-action="recon-page" data-offset="${Math.max(0, (app.reconOffset || 0) - 50)}" ${(app.reconOffset || 0) <= 0 ? "disabled" : ""}>Trang trước</button>
        <button data-action="recon-page" data-offset="${(app.reconOffset || 0) + 50}" ${(app.reconOffset || 0) + 50 >= Number(page.total) ? "disabled" : ""}>Trang sau</button>
      </div>
    </div>`;
}

async function reviewView() {
  setTitle("Duyệt kết quả");
  const runId = app.route.runId || app.openedRun;
  if (!runId) {
    viewEl.innerHTML = `<div class="card"><div class="banner warn">Chưa có run đối chiếu. Hãy chạy đối chiếu trước.</div></div>`;
    return;
  }
  loadingView();
  const summary = await runTask("Tải hàng đợi duyệt", () => api("recon_summary", { input: { runId } }));
  if (!summary) return;
  const side = app.review.side;
  const outcome = app.review.outcome;
  const page = await runTask("Tải dòng cần duyệt", () => api("recon_page", {
    input: { runId, side, outcome: outcome || null, req: { offset: 0, limit: 100 } },
  }));
  if (!page) return;
  app.reconRows = page;
  const selection = app.review.selection;
  const selectedA = selection.a;
  const selectedB = selection.b;
  const compare = (side === "a" ? selectedA : selectedB);
  const counts = S.mergeOutcomeCounts(summary);
  const risky = !S.canBulkConfirm(outcome);
  viewEl.innerHTML = `
    <div class="card">
      <div class="row between">
        <div><strong>Run:</strong> <code>${esc(runId)}</code></div>
        <a href="#/p/${encodeURIComponent(app.project)}/recon/${encodeURIComponent(runId)}">Xem tổng hợp</a>
      </div>
      <div class="tabs" style="margin-top:10px">
        <button class="${outcome === "" ? "active" : ""}" data-action="review-outcome" data-outcome="">Tất cả</button>
        ${counts.map((row) => `<button class="${outcome === row.outcome ? "active" : ""}" data-action="review-outcome" data-outcome="${esc(row.outcome)}">${esc(row.label)} (A: ${esc(row.a)} · B: ${esc(row.b)})</button>`).join("")}
      </div>
      <div class="tabs" style="margin-top:8px">
        <button class="${side === "a" ? "active" : ""}" data-action="review-side" data-side="a">Phía A</button>
        <button class="${side === "b" ? "active" : ""}" data-action="review-side" data-side="b">Phía B</button>
      </div>
      ${risky ? `<div class="banner warn" style="margin-top:10px">Kết quả ${esc(S.outcomeLabel(outcome))} không hỗ trợ xác nhận hàng loạt. Hãy xem từng dòng và so sánh hai phía.</div>` : ""}
    </div>
    <div class="grid-2">
      <div class="card">
        <h2>Hàng đợi (${esc(S.formatCount(page.total))})</h2>
        ${page.items.length ? `<div class="table-wrap"><table><thead><tr><th>Chọn</th><th>Row</th><th>Kết quả</th><th>Dữ liệu</th></tr></thead><tbody>
          ${page.items.map((row, index) => `<tr>
            <td><button data-action="select-review" data-index="${index}" class="${selection[side] && selection[side].row === row.row ? "primary" : ""}">${selection[side] && selection[side].row === row.row ? "Đang chọn" : "Chọn"}</button></td>
            <td>${esc(row.row)}</td><td>${badge(row.outcome)}</td>
            <td>${esc(row.values.map((v) => `${v.header}: ${v.value}`).join(" · "))}</td>
          </tr>`).join("")}
        </tbody></table></div>` : `<div class="banner muted">Không có dòng cho bộ lọc này.</div>`}
      </div>
      <div class="card">
        <h2>So sánh hai phía</h2>
        <div class="compare-grid">
          ${renderReviewSelection("a", selectedA)}
          ${renderReviewSelection("b", selectedB)}
        </div>
        <label class="field" style="margin-top:10px">Lý do / ghi chú
          <input id="decision-reason" placeholder="Không bắt buộc" />
        </label>
        <div class="row" style="margin-top:10px">
          <button data-action="recon-decide" data-action-name="confirm" ${selectedA && selectedB ? "" : "disabled"}>Xác nhận</button>
          <button class="danger" data-action="recon-decide" data-action-name="reject" ${selectedA && selectedB ? "" : "disabled"}>Từ chối</button>
          <button data-action="recon-decide" data-action-name="unmatch" ${selectedA && selectedB ? "" : "disabled"}>Bỏ ghép</button>
          <button data-action="recon-decide" data-action-name="note" ${selectedA || selectedB ? "" : "disabled"}>Ghi chú</button>
        </div>
        <p class="muted small">Không có nút xác nhận nào tự động focus; khác biệt được hiển thị bằng chữ và ký hiệu.</p>
        ${compare ? `<p class="muted small">Đang chọn phía ${side.toUpperCase()} row ${esc(compare.row)}.</p>` : ""}
      </div>
    </div>`;
}

function renderReviewSelection(side, selected) {
  const label = side === "a" ? "Phía A" : "Phía B";
  if (!selected) return `<div class="side-panel"><h3>${label}</h3><div class="muted">Chưa chọn dòng</div></div>`;
  return `<div class="side-panel"><h3>${label} · row ${esc(selected.row)} ${badge(selected.outcome)}</h3>
    <dl class="kv">${selected.values.map((v) => `<dt>${esc(v.header)}</dt><dd>${esc(v.value)}</dd>`).join("")}</dl>
    <div class="muted small">hash: ${esc(String(selected.rowHash || selected.row_hash || "").slice(0, 16))}…</div>
  </div>`;
}

async function historyView() {
  setTitle("Lịch sử");
  loadingView();
  const entries = await runTask("Tải lịch sử", () => api("audit_page", { input: { limit: 100 } }));
  if (!entries) return;
  viewEl.innerHTML = `
    <div class="card">
      <h2>Undo / Redo</h2>
      <div class="banner muted">Undo/redo cho patch và decision chưa nối vào UI trong bản này; lịch sử audit bên dưới là bằng chứng chỉ đọc.</div>
    </div>
    <div class="card">
      <h2>Audit timeline</h2>
      ${entries.length ? `<div class="table-wrap"><table><thead><tr><th>Seq</th><th>Thời điểm</th><th>Loại</th><th>Nội dung</th></tr></thead><tbody>
        ${entries.map((entry) => `<tr><td>${esc(entry.seq)}</td><td>${esc(entry.at)}</td><td>${esc(entry.kind)}</td><td><code>${esc(entry.body)}</code></td></tr>`).join("")}
      </tbody></table></div>` : `<div class="banner muted">Chưa có sự kiện audit.</div>`}
    </div>`;
}

function exportView() {
  setTitle("Xuất kết quả");
  const datasets = app.datasets;
  const plan = app.exportPlan;
  const manifest = app.exportManifest;
  const losses = plan ? plan.losses : [];
  viewEl.innerHTML = `
    <div class="card">
      <h2>Chọn dataset để xuất</h2>
      <div class="row">
        <select id="export-dataset">${datasets.map((d) => `<option value="${esc(d.id)}" data-revision="${esc(d.headRevision)}">${esc(d.id)} (${esc(d.rowCount)} dòng, rev ${esc(d.headRevision)})</option>`).join("")}</select>
        <button class="primary" data-action="export-plan" ${datasets.length ? "" : "disabled"}>Tạo kế hoạch xuất</button>
      </div>
      ${!datasets.length ? `<div class="banner muted" style="margin-top:10px">Chưa có dataset để xuất.</div>` : ""}
    </div>
    ${plan ? `<div class="card">
      <h2>Kế hoạch ${esc(plan.planId)}</h2>
      ${losses.length ? `<div class="banner warn"><strong>${losses.length} mục mất mát cần xác nhận:</strong><ul>${losses.map((loss) => `<li>${esc(loss)}</li>`).join("")}</ul></div>
        <label class="row" style="margin-top:8px"><input type="checkbox" id="ack-losses"> Tôi đã xem và chấp nhận các mục mất mát trên</label>` : `<div class="banner ok">Không có mất mát dữ liệu dự kiến.</div>`}
      <div class="row" style="margin-top:10px">
        <button data-action="export-pick">Chọn nơi lưu .xlsx</button>
        <span id="export-destination" class="muted small">${esc(app.exportTicket ? app.exportTicket.name : "Chưa chọn nơi lưu")}</span>
        <button class="primary" data-action="export-start" ${app.exportTicket ? "" : "disabled"}>Xuất và xác minh</button>
      </div>
    </div>` : ""}
    ${manifest ? `<div class="card"><h2>Xuất thành công</h2>
      <dl class="kv">
        <dt>Tệp</dt><dd>${esc(manifest.fileName)}</dd>
        <dt>SHA-256</dt><dd><code>${esc(manifest.sha256)}</code></dd>
        <dt>Sheet</dt><dd>${esc(manifest.sheets.map((s) => `${s.name} (${s.rows} dòng)`).join(", "))}</dd>
      </dl>
      <div class="banner ok" style="margin-top:8px">Tệp đã được reopen và xác minh trước khi công bố.</div>
    </div>` : ""}`;
}

async function renderRoute() {
  const route = S.parseHash(window.location.hash);
  app.route = route;
  if (route.page === "projects") {
    await renderProjects();
    return;
  }
  try {
    await ensureProject(route.project);
  } catch (error) {
    showError(error);
    window.location.hash = "#/projects";
    return;
  }
  renderNav();
  if (!app.datasets.length) {
    const datasets = await runTask("Tải dataset", () => api("dataset_list"));
    if (datasets) app.datasets = datasets;
  }
  try {
    switch (route.page) {
      case "files": await filesView(); break;
      case "quality": await qualityView(); break;
      case "recon/new": reconNewView(); break;
      case "recon-run": await renderReconRun(route.runId); break;
      case "review": await reviewView(); break;
      case "history": await historyView(); break;
      case "export": exportView(); break;
      default: await filesView();
    }
  } catch (error) {
    showError(error);
  }
}

function updateDraftFromElement(target) {
  if (!app.reconDraft) app.reconDraft = defaultReconDraft();
  const draft = app.reconDraft;
  const passField = target.dataset.reconPass;
  const passIndex = Number(target.dataset.index);
  if (passField && Number.isInteger(passIndex) && draft.passes[passIndex]) {
    if (passField === "identity") draft.passes[passIndex].identity = target.checked;
    else draft.passes[passIndex][passField] = target.value;
  }
  const keyField = target.dataset.reconKey;
  if (keyField) {
    const p = Number(target.dataset.pass);
    const k = Number(target.dataset.key);
    if (draft.passes[p] && draft.passes[p].keys[k]) draft.passes[p].keys[k][keyField] = target.value;
  }
  const compareField = target.dataset.reconCompare;
  const compareIndex = Number(target.dataset.index);
  if (compareField && Number.isInteger(compareIndex) && draft.compares[compareIndex]) {
    draft.compares[compareIndex][compareField] = target.value;
  }
}

document.addEventListener("change", (event) => {
  const target = event.target;
  if (!(target instanceof HTMLElement)) return;
  if (target.dataset.reconPass || target.dataset.reconKey || target.dataset.reconCompare) {
    updateDraftFromElement(target);
  }
});

document.addEventListener("click", async (event) => {
  const target = event.target instanceof Element ? event.target.closest("[data-action]") : null;
  if (!target) return;
  const action = target.dataset.action;
  if (action === "close-error") { if (dialog.open) dialog.close(); return; }
  if (action === "open-project") {
    window.location.hash = S.projectHash(target.dataset.name, "files");
    return;
  }
  if (action === "pick-files") {
    const tickets = await runTask("Chọn tệp", () => api("import_pick_files"));
    if (tickets) {
      app.files.tickets = tickets;
      await filesView();
    }
    return;
  }
  if (action === "start-import") {
    const tickets = app.files.tickets.map((t) => t.ticket);
    if (!tickets.length) return;
    const ok = await runTask("Nhập tệp", () => api("import_start", { input: { tickets } }));
    if (ok) {
      app.files.tickets = [];
      await filesView();
    }
    return;
  }
  if (action === "open-sheet") {
    const sourceId = target.dataset.source;
    const sheetId = target.dataset.sheet;
    const source = app.files.sources.find((s) => s.sourceId === sourceId);
    const sheet = source && source.sheets.find((s) => s.sheetId === sheetId);
    if (!sheet) return;
    app.files.selectedSheet = sheet;
    app.files.preview = null;
    app.files.proposal = null;
    app.files.proposals = null;
    await loadPreview(sheetId, 0);
    const proposals = await runTask("Đề xuất bảng", () => api("import_proposals", { input: { sourceId } }));
    if (proposals) {
      app.files.proposals = proposals;
      app.files.proposal = proposals.find((p) => p.columns && p.columns.length) || proposals[0] || null;
    }
    await filesView();
    return;
  }
  if (action === "preview-page") {
    const sheet = app.files.selectedSheet;
    if (!sheet) return;
    await loadPreview(sheet.sheetId, Number(target.dataset.offset || 0));
    await filesView();
    return;
  }
  if (action === "confirm-table") {
    await confirmTableFromUi();
    return;
  }
  if (action === "dataset-preview") {
    const id = target.dataset.id;
    const preview = await runTask("Xem dataset", () => api("dataset_page", {
      input: { datasetId: id, revision: Number(target.dataset.revision || 0), req: { offset: 0, limit: 20 } },
    }));
    if (preview) {
      app.files.datasetPreview = preview;
      await filesView();
    }
    return;
  }
  if (action === "quality-run") {
    const datasetId = document.getElementById("quality-dataset").value;
    const result = await runTask("Kiểm tra chất lượng", () => api("quality_run", { input: { datasetId } }));
    if (result) { app.quality = result; await qualityView(); }
    return;
  }
  if (action === "recon-add-pass") {
    if (!app.reconDraft) app.reconDraft = defaultReconDraft();
    app.reconDraft.passes.push({ id: `p${app.reconDraft.passes.length + 1}`, kind: "exact", identity: true, profile: "", keys: [{ a: "", b: "" }] });
    reconNewView();
    return;
  }
  if (action === "recon-remove-pass") {
    const index = Number(target.dataset.pass);
    if (app.reconDraft.passes.length > 1) {
      app.reconDraft.passes.splice(index, 1);
      reconNewView();
    }
    return;
  }
  if (action === "recon-add-key") {
    const index = Number(target.dataset.pass);
    app.reconDraft.passes[index].keys.push({ a: "", b: "" });
    reconNewView();
    return;
  }
  if (action === "recon-remove-key") {
    const p = Number(target.dataset.pass);
    const k = Number(target.dataset.key);
    if (app.reconDraft.passes[p].keys.length > 1) {
      app.reconDraft.passes[p].keys.splice(k, 1);
      reconNewView();
    }
    return;
  }
  if (action === "recon-add-compare") {
    app.reconDraft.compares.push({ a: "", b: "", tolerance: "0", toleranceDays: "0" });
    reconNewView();
    return;
  }
  if (action === "recon-validate") {
    const config = collectReconConfig();
    const ok = await runTask("Kiểm tra cấu hình", () => api("recon_validate", { input: { config } }));
    if (ok) setStatus("recon-status", "Cấu hình hợp lệ.");
    return;
  }
  if (action === "recon-start") {
    const config = collectReconConfig();
    const result = await runTask("Chạy đối chiếu", () => api("recon_start", { input: { config } }));
    if (result) {
      app.openedRun = result.runId;
      window.location.hash = S.projectHash(app.project, `recon/${result.runId}`);
    }
    return;
  }
  if (action === "recon-outcome") {
    app.reconOutcome = target.dataset.outcome;
    app.reconOffset = 0;
    await renderReconRun(app.openedRun);
    return;
  }
  if (action === "recon-side") {
    app.review.side = target.dataset.side;
    app.reconOffset = 0;
    await renderReconRun(app.openedRun);
    return;
  }
  if (action === "recon-page") {
    app.reconOffset = Number(target.dataset.offset || 0);
    await renderReconRun(app.openedRun);
    return;
  }
  if (action === "review-outcome") {
    app.review.outcome = target.dataset.outcome;
    await reviewView();
    return;
  }
  if (action === "review-side") {
    app.review.side = target.dataset.side;
    await reviewView();
    return;
  }
  if (action === "select-review") {
    const index = Number(target.dataset.index);
    const row = app.reconRows && app.reconRows.items[index];
    if (row) {
      app.review.selection[app.review.side] = {
        row: row.row,
        outcome: row.outcome,
        rowHash: row.rowHash,
        values: row.values,
      };
      await reviewView();
    }
    return;
  }
  if (action === "recon-decide") {
    const runId = app.route.runId || app.openedRun;
    const selection = app.review.selection;
    const actionName = target.dataset.actionName;
    const rowsA = selection.a ? [selection.a.row] : [];
    const rowsB = selection.b ? [selection.b.row] : [];
    const hashes = [];
    if (selection.a) hashes.push(selection.a.rowHash);
    if (selection.b) hashes.push(selection.b.rowHash);
    const reason = document.getElementById("decision-reason").value || null;
    const result = await runTask("Áp dụng quyết định", () => api("recon_decide", {
      input: { runId, decision: { action: actionName, rowsA, rowsB, expectedRowHashes: hashes, reason } },
    }));
    if (result) {
      app.review.selection = {};
      await reviewView();
    }
    return;
  }
  if (action === "export-plan") {
    const select = document.getElementById("export-dataset");
    const datasetId = select.value;
    const selected = select.options[select.selectedIndex];
    const revision = Number(selected && selected.dataset.revision ? selected.dataset.revision : 0);
    const result = await runTask("Tạo kế hoạch xuất", () => api("export_plan", { input: { datasetId, revision } }));
    if (result) {
      app.exportPlan = result;
      app.exportTicket = null;
      app.exportManifest = null;
      exportView();
    }
    return;
  }
  if (action === "export-pick") {
    const tickets = await runTask("Chọn nơi lưu", () => api("export_pick_destination"));
    if (tickets) {
      app.exportTicket = tickets.find((ticket) => ticket.ticket) || null;
      if (!app.exportTicket) showError({ code: "USR-1000", messageKey: "error.export.destination" });
      exportView();
    }
    return;
  }
  if (action === "export-start") {
    if (!app.exportPlan || !app.exportTicket) return;
    const ack = document.getElementById("ack-losses");
    const acknowledgedLosses = !ack || ack.checked;
    const result = await runTask("Xuất và xác minh", () => api("export_start", {
      input: { planId: app.exportPlan.planId, ticket: app.exportTicket.ticket, acknowledgedLosses },
    }));
    if (result) {
      app.exportManifest = result;
      app.exportPlan = null;
      app.exportTicket = null;
      exportView();
    }
    return;
  }
  if (action === "pick-backup") {
    const tickets = await runTask("Chọn backup", () => api("backup_pick"));
    if (tickets && tickets.length) {
      app.backupTicket = tickets[0].ticket;
      app.backupName = tickets[0].name;
      await renderProjects();
    }
    return;
  }
  if (action === "restore-project") {
    const name = document.getElementById("restore-name").value.trim();
    if (!name || !app.backupTicket) return;
    const info = await runTask("Khôi phục project", () => api("project_restore", {
      input: { name, ticket: app.backupTicket },
    }));
    if (info) {
      app.backupTicket = null;
      app.backupName = "";
      window.location.hash = S.projectHash(info.name, "files");
    }
    return;
  }
});

function setStatus(id, text, isError) {
  const el = document.getElementById(id);
  if (!el) return;
  el.textContent = text;
  el.className = isError ? "error small" : "muted small";
}

async function loadPreview(sheetId, offset) {
  const preview = await runTask("Xem trước sheet", () => api("sheet_preview", {
    input: { sheetId, req: { offset, limit: 50 } },
  }));
  if (preview) app.files.preview = preview;
}

async function confirmTableFromUi() {
  const proposal = app.files.proposal;
  const sheet = app.files.selectedSheet;
  if (!proposal || !sheet) return;
  const typeSelects = [...document.querySelectorAll(".col-logical")];
  const headerRow = Number(document.getElementById("header-row").value || proposal.headerRow || proposal.header_row || 0);
  const columns = proposal.columns.map((c, index) => ({
    source_col: c.source_col,
    header: c.header,
    logical: typeSelects[index] ? typeSelects[index].value : (c.logical || "text"),
    norm: {
      profile: "strict",
      profile_version: 1,
      date_pattern: null,
      decimal_separator: null,
      grouping_separator: null,
      strip_leading_zeros: false,
      currency: null,
    },
  }));
  const spec = {
    dataset: crypto.randomUUID(),
    sheet: sheet.sheetId,
    region: proposal.region,
    header_row: headerRow,
    data_start_row: headerRow + 1,
    total_rows: proposal.totalRows || proposal.total_rows || [],
    date_1904: false,
    columns,
  };
  const taskId = await runTask("Lưu dataset", () => api("import_confirm", {
    input: { sheetId: sheet.sheetId, spec },
  }));
  if (taskId) setStatus("confirm-status", `Đã lưu dataset, task ${taskId}`);
  const datasets = await runTask("Tải dataset", () => api("dataset_list"));
  if (datasets) app.datasets = datasets;
}

document.getElementById("project-form")?.addEventListener("submit", () => {});
document.addEventListener("submit", async (event) => {
  const form = event.target;
  if (!(form instanceof HTMLFormElement) || form.id !== "project-form") return;
  event.preventDefault();
  const name = document.getElementById("project-name").value.trim();
  const info = await runTask("Tạo project", () => api("project_create", { input: { name } }));
  if (info) window.location.hash = S.projectHash(info.name, "files");
});

document.getElementById("backup-project").addEventListener("click", async () => {
  if (!app.project) return;
  const result = await runTask("Sao lưu project", () => api("backup_create"));
  if (result) {
    document.getElementById("backup-status").textContent = `${result.fileName} (${result.sha256.slice(0, 12)}…)`;
  }
});

window.addEventListener("hashchange", () => { renderRoute(); });
renderRoute();
