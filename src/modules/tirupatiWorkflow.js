const HTTP_BASE = "http://127.0.0.1:5008";

function getTauriInvoke() {
  if (typeof window === "undefined") return null;
  return window.__TAURI__?.core?.invoke
    || window.__TAURI_INTERNALS__?.invoke
    || window.__TAURI__?.invoke
    || window.__TAURI__?.tauri?.invoke
    || null;
}

function escapeHtml(value) {
  return String(value ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

export const TptyCourtTableUI = (() => {
  let root = null;
  let requestVersion = 0;
  let cachedRecords = [];
  let cachedError = "";
  let hasLoaded = false;

  function renderRows(records) {
    if (!records.length) {
      return `<tr><td class="tpty-empty" colspan="7">No court records found.</td></tr>`;
    }
    return records.map((record) => `
      <tr>
        <td>${escapeHtml(record.id)}</td>
        <td>${escapeHtml(record.case_type)}</td>
        <td>${escapeHtml(record.case_number)}</td>
        <td>${escapeHtml(record.year)}</td>
        <td>${escapeHtml(record.opponent)}</td>
        <td>${escapeHtml(record.next_hearing)}</td>
        <td>${escapeHtml(record.status)}</td>
      </tr>
    `).join("");
  }

  function render(target, records = [], error = "") {
    if (!target) return;
    target.innerHTML = `
      <header class="tpty-court-table-header">
        <div>
          <span class="tpty-court-kicker">LEG-02 · COURT RECORDS</span>
          <h2>Tpty Court Update</h2>
        </div>
      </header>
      ${error ? `<div class="tpty-court-error" role="alert">${escapeHtml(error)}</div>` : ""}
      <div class="tpty-court-table-wrap">
        <table class="tpty-court-table">
          <thead>
            <tr>
              <th>ID</th>
              <th>Case Type</th>
              <th>Case Number</th>
              <th>Year</th>
              <th>Opponent</th>
              <th>Next Hearing</th>
              <th>Status</th>
            </tr>
          </thead>
          <tbody>${renderRows(records)}</tbody>
        </table>
      </div>
    `;
  }

  async function loadRecords() {
    const target = root;
    const version = requestVersion;
    if (!target) return;
    try {
      const nativeInvoke = getTauriInvoke();
      if (nativeInvoke) {
        const records = await nativeInvoke("get_tpty_court_cases");
        if (root && requestVersion === version) {
          cachedRecords = Array.isArray(records) ? records : [];
          cachedError = "";
          hasLoaded = true;
          render(root, cachedRecords);
        }
        return;
      }
      const response = await fetch(`${HTTP_BASE}/tpty/court-cases`);
      const data = await response.json();
      if (!response.ok) throw new Error(data.error || `Court database returned HTTP ${response.status}`);
      if (root && requestVersion === version) {
        cachedRecords = data.records || [];
        cachedError = "";
        hasLoaded = true;
        render(root, cachedRecords);
      }
    } catch (error) {
      if (root && requestVersion === version) {
        cachedRecords = [];
        cachedError = error.message || "Could not read court records.";
        hasLoaded = true;
        render(root, cachedRecords, cachedError);
      }
    }
  }

  function mount(target) {
    if (root === target) return;
    const shouldLoad = root === null;
    root = target;
    render(root, cachedRecords, cachedError);
    if (shouldLoad || !hasLoaded) {
      requestVersion += 1;
      loadRecords();
    }
  }

  function unmount() {
    if (root) {
      root = null;
      requestVersion += 1;
    }
  }

  return { mount, unmount, loadRecords };
})();

export const TirupatiWorkflowUI = TptyCourtTableUI;
