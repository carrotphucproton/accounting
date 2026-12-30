const invoke = window.__TAURI__.core.invoke;
let tickets = [];
let sources = [];
let selectedSheet = null;
let proposal = null;

function setText(id, text, isError = false) {
  const el = document.getElementById(id);
  el.textContent = text;
  el.className = isError ? "error" : "muted";
}

async function call(cmd, args) {
  try {
    return await invoke(cmd, args);
  } catch (error) {
    const message = typeof error === "object" && error && error.messageKey
      ? `${error.code}: ${error.messageKey}`
      : String(error);
    throw new Error(message);
  }
}

async function createOrOpen(cmd) {
  const name = document.getElementById("project-name").value.trim();
  try {
    const info = await call(cmd, { input: { name } });
    setText("project-status", `Đang mở: ${info.name}`);
  } catch (error) {
    setText("project-status", error.message, true);
  }
}

document.getElementById("create-project").onclick = () => createOrOpen("project_create");
document.getElementById("open-project").onclick = () => createOrOpen("project_open");

document.getElementById("pick-files").onclick = async () => {
  try {
    tickets = await call("import_pick_files", {});
    const names = tickets.map((t) => t.name).join(", ");
    setText("ticket-status", tickets.length ? `Đã chọn: ${names}` : "Chưa chọn tệp");
  } catch (error) {
    setText("ticket-status", error.message, true);
  }
};

document.getElementById("start-import").onclick = async () => {
  if (!tickets.length) {
    setText("ticket-status", "Hãy chọn tệp trước", true);
    return;
  }
  try {
    const taskId = await call("import_start", { input: { tickets: tickets.map((t) => t.ticket) } });
    tickets = [];
    setText("ticket-status", `Đã nhập, task ${taskId}`);
    sources = await call("import_sources", {});
    renderSources();
  } catch (error) {
    setText("ticket-status", error.message, true);
  }
};

function renderSources() {
  const root = document.getElementById("sources");
  root.innerHTML = "";
  for (const source of sources) {
    const header = document.createElement("p");
    header.textContent = `${source.name} (${source.sha256.slice(0, 12)}…)`;
    root.appendChild(header);
    for (const sheet of source.sheets) {
      const button = document.createElement("button");
      const failed = sheet.status !== "ok";
      const warningText = sheet.warnings.length ? ` [Cảnh báo: ${sheet.warnings.join(", ")}]` : "";
      const errorText = sheet.errorCode ? ` [Lỗi: ${sheet.errorCode}]` : "";
      button.textContent = `${sheet.name} (${sheet.status}, ${sheet.cells} ô)${warningText}${errorText}`;
      button.disabled = failed;
      button.title = failed ? "Sheet lỗi không thể xem trước" : "";
      if (!failed) button.onclick = () => openSheet(source, sheet);
      root.appendChild(button);
      if (failed || sheet.warnings.length) {
        const info = document.createElement("p");
        info.className = "error";
        info.textContent = `Sheet ${sheet.name}: ${sheet.status}${errorText}${warningText}`;
        root.appendChild(info);
      }
    }
  }
}

async function openSheet(source, sheet) {
  if (sheet.status !== "ok") return;
  selectedSheet = sheet;
  try {
    const page = await call("sheet_preview", {
      input: { sheetId: sheet.sheetId, req: { offset: 0, limit: 50 } },
    });
    renderPreview(page.items);
    const proposals = await call("import_proposals", { input: { sourceId: source.sourceId } });
    proposal = proposals[0] || null;
    document.getElementById("confirm").disabled = !proposal;
  } catch (error) {
    setText("ticket-status", error.message, true);
  }
}

function renderPreview(cells) {
  const rows = new Map();
  for (const cell of cells) {
    if (!rows.has(cell.row)) rows.set(cell.row, []);
    rows.get(cell.row).push(cell);
  }
  const table = document.createElement("table");
  for (const [row, rowCells] of [...rows.entries()].sort((a, b) => a[0] - b[0])) {
    const tr = document.createElement("tr");
    const th = document.createElement("th");
    th.textContent = row + 1;
    tr.appendChild(th);
    for (const cell of [...rowCells].sort((a, b) => a.col - b.col)) {
      const td = document.createElement("td");
      td.textContent = cell.value;
      tr.appendChild(td);
    }
    table.appendChild(tr);
  }
  const root = document.getElementById("preview");
  root.innerHTML = "";
  root.appendChild(table);
}

document.getElementById("confirm").onclick = async () => {
  if (!selectedSheet || !proposal) return;
  const region = proposal.region;
  const columns = proposal.columns.map((c) => ({
    source_col: c.source_col,
    header: c.header,
    logical: c.logical,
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
    sheet: selectedSheet.sheetId,
    region,
    header_row: proposal.header_row,
    data_start_row: proposal.header_row + 1,
    total_rows: proposal.total_rows,
    date_1904: false,
    columns,
  };
  try {
    const taskId = await call("import_confirm", {
      input: { sheetId: selectedSheet.sheetId, spec },
    });
    setText("dataset", `Đã lưu dataset, task ${taskId}`);
  } catch (error) {
    setText("dataset", error.message, true);
  }
};
