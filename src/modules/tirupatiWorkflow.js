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

function renderCourtRows(records) {
  if (!records.length) {
    return `<tr><td class="tpty-empty" colspan="7">No court records found.</td></tr>`;
  }
  return records.map((record) => `
    <tr>
      <td>${escapeHtml(record.id)}</td>
      <td>${escapeHtml(record.type)}</td>
      <td>${escapeHtml(record.number)}</td>
      <td>${escapeHtml(record.year)}</td>
      <td>${escapeHtml(record.opponent)}</td>
      <td>${escapeHtml(record.next)}</td>
      <td>${escapeHtml(record.status)}</td>
    </tr>
  `).join("");
}

function renderCourtTableSection(records, error = "") {
  return `
    ${error ? `<div class="tpty-court-error" role="alert">${escapeHtml(error)}</div>` : ""}
    <div class="tpty-court-table-wrap">
      <table class="tpty-court-table">
        <thead>
          <tr>
            <th>ID</th>
            <th>Type</th>
            <th>Number</th>
            <th>Year</th>
            <th>Opponent</th>
            <th>Next</th>
            <th>Status</th>
          </tr>
        </thead>
        <tbody>${renderCourtRows(records)}</tbody>
      </table>
    </div>
  `;
}

async function fetchCourtRecords(tauriCommand, httpPath) {
  const nativeInvoke = getTauriInvoke();
  if (nativeInvoke) {
    const records = await nativeInvoke(tauriCommand);
    return Array.isArray(records) ? records : [];
  }
  const response = await fetch(`${HTTP_BASE}${httpPath}`);
  const data = await response.json();
  if (!response.ok) throw new Error(data.error || `Court database returned HTTP ${response.status}`);
  return data.records || [];
}

function createCourtWorkflowUI({
  idPrefix,
  title,
  ariaLabel,
  tauriCommand,
  httpCasesPath,
  workflowBasePath,
  clearFinishedOnMount = false,
}) {
  let root = null;
  let requestVersion = 0;
  let cachedRecords = [];
  let cachedError = "";
  let hasLoaded = false;
  let selectedCaseId = "";
  let workflow = null;
  let availableStages = [];
  let workflowError = "";
  let workflowBusy = false;
  let workflowSocket = null;

  const selectId = `${idPrefix}-case-select`;
  const startBtnId = `${idPrefix}-workflow-start`;

  function workflowStatusClass(status) {
    return String(status || "Pending").toLowerCase().replace(/[^a-z]+/g, "-");
  }

  function renderWorkflowStages(stages = []) {
    if (!stages.length) {
      return `<li class="tirupati-workflow-empty">Start a workflow to see its stages.</li>`;
    }
    return stages.map((stage, index) => {
      const state = workflowStatusClass(stage.status);
      const icon = stage.status === "Success" ? "✓"
        : stage.status === "Running" ? "•"
          : stage.status === "Failed" ? "!"
            : stage.status === "Blocked" || stage.status === "Paused" ? "Ⅱ" : "";
      return `
        <li class="tirupati-stage tirupati-stage-${escapeHtml(state)} ${workflow?.current_stage_id === stage.stage_id ? "is-current" : ""}">
          <span class="tirupati-stage-icon" aria-hidden="true">${icon}</span>
          <span class="tirupati-stage-number">${escapeHtml(stage.stage_id || String(index + 1).padStart(2, "0"))}</span>
          <span class="tirupati-stage-content">
            <strong>${escapeHtml(stage.stage_name)}</strong>
            <small>${escapeHtml(stage.message || stage.description || "Waiting")}</small>
            ${stage.error_message ? `<small class="tirupati-stage-error">${escapeHtml(stage.error_message)}</small>` : ""}
          </span>
          ${stage.duration_ms != null ? `<time>${escapeHtml(stage.duration_ms)} ms</time>` : ""}
        </li>
      `;
    }).join("");
  }

  function renderWorkflow(records) {
    const activeWorkflow = workflow;
    const stages = activeWorkflow?.stages || availableStages;
    const status = activeWorkflow?.status || "Ready";
    const isConnected = typeof WebSocket !== "undefined" && workflowSocket?.readyState === WebSocket.OPEN;
    const currentStage = stages.find((stage) => stage.status === "Running")
      || stages.find((stage) => stage.status === "Failed")
      || stages.find((stage) => stage.status === "Paused")
      || stages.find((stage) => stage.status === "Blocked" && stage.stage_id !== "14")
      || [...stages].reverse().find((stage) => ["Failed", "Blocked", "Paused"].includes(stage.status))
      || [...stages].reverse().find((stage) => stage.status === "Success");
    const currentStageLabel = currentStage
      ? `${currentStage.stage_id} · ${currentStage.stage_name}`
      : "Waiting for a case";
    const completedStages = stages.filter((stage) => stage.status === "Success").length;
    const selectedCaseAvailable = records.some((record) => String(record.id) === selectedCaseId);
    return `
      <section class="tirupati-workflow" aria-label="${escapeHtml(ariaLabel)}">
        <header class="tirupati-workflow-header">
          <div>
            <span class="tirupati-kicker">CASE PROCESSING</span>
            <h2>${escapeHtml(title)}</h2>
          </div>
          <span class="tirupati-connection ${isConnected ? "is-connected" : ""}">
            <i aria-hidden="true"></i>${isConnected ? "LIVE" : "CONNECTING"}
          </span>
        </header>
        <div class="tirupati-case-controls">
          <label for="${escapeHtml(selectId)}">Select case</label>
          <select id="${escapeHtml(selectId)}" ${records.length ? "" : "disabled"}>
            <option value="">Choose by S.No and Number</option>
            ${records.map((record) => `
              <option value="${escapeHtml(record.id)}" ${selectedCaseId === String(record.id) ? "selected" : ""}>
                S.No ${escapeHtml(record.id)} · Case No. ${escapeHtml(record.number)} (${escapeHtml(record.type)}/${escapeHtml(record.year)})
              </option>
            `).join("")}
          </select>
          <button type="button" class="tirupati-start-btn" id="${escapeHtml(startBtnId)}" ${workflowBusy || !selectedCaseAvailable ? "disabled" : ""}>
            ${workflowBusy ? "Running..." : "Run Case"}
          </button>
        </div>
        ${workflowError ? `<div class="tirupati-workflow-error" role="alert">${escapeHtml(workflowError)}</div>` : ""}
        <div class="tirupati-progress-strip" aria-live="polite">
          <span class="tirupati-run-state state-${escapeHtml(workflowStatusClass(status))}" role="status">${escapeHtml(status)}</span>
          <span><small>Current stage</small><strong>${escapeHtml(currentStageLabel)}</strong></span>
          <span class="tirupati-stage-count">${completedStages} / ${stages.length || 14} complete</span>
        </div>
        <section class="tirupati-timeline-section">
          <h3>Workflow stages <span>${completedStages} / ${stages.length || 14}</span></h3>
          <ol class="tirupati-workflow-timeline">${renderWorkflowStages(stages)}</ol>
        </section>
      </section>
    `;
  }

  function render(target, records = [], error = "") {
    if (!target) return;
    target.innerHTML = `
      ${renderCourtTableSection(records, error)}
      ${renderWorkflow(records)}
    `;
    target.querySelector(`#${selectId}`)?.addEventListener("change", (event) => {
      selectedCaseId = event.currentTarget.value;
      if (clearFinishedOnMount && !workflowBusy) {
        workflow = null;
        workflowError = "";
        render(root, cachedRecords, cachedError);
        return;
      }
      const startButton = target.querySelector(`#${startBtnId}`);
      if (startButton) {
        startButton.disabled = workflowBusy || !records.some((record) => String(record.id) === selectedCaseId);
      }
    });
    target.querySelector(`#${startBtnId}`)?.addEventListener("click", startWorkflow);
  }

  function updateWorkflow(nextWorkflow) {
    workflow = nextWorkflow;
    workflowError = "";
    if (root) render(root, cachedRecords, cachedError);
  }

  function handleWorkflowEvent(event) {
    if (event.type === "workflow.snapshot") {
      const workflows = event.workflows || [];
      const latest = workflows[workflows.length - 1] || null;
      workflow = (clearFinishedOnMount && latest && latest.status !== "Running") ? null : latest;
      if (workflow?.case?.id != null) selectedCaseId = String(workflow.case.id);
      else if (clearFinishedOnMount) selectedCaseId = "";
      availableStages = event.stages || [];
      workflowError = "";
    } else if (event.type === "workflow.started") {
      if (event.case?.id != null) selectedCaseId = String(event.case.id);
      updateWorkflow(event);
    } else if (event.type === "workflow.stage" && workflow?.workflow_id === event.workflow_id) {
      const stages = (workflow.stages || []).map((stage) => stage.stage_id === event.stage_id
        ? { ...stage, ...event }
        : stage);
      workflow = {
        ...workflow,
        stages,
        current_stage_id: event.status === "Running" ? event.stage_id : null,
        status: ["Failed", "Blocked"].includes(event.status) ? event.status : workflow.status,
        updated_at: event.end_timestamp || event.start_timestamp || workflow.updated_at,
      };
      if (event.stage_id === "12" && event.status === "Success") {
        loadRecords();
      }
    } else if (event.type === "workflow.log" && workflow?.workflow_id === event.workflow_id) {
      workflow = { ...workflow, logs: [...(workflow.logs || []), event] };
    }
    if (root) render(root, cachedRecords, cachedError);
  }

  function connectWorkflowEvents() {
    if (typeof WebSocket === "undefined") return;
    const socketBase = HTTP_BASE.replace(/^http/, "ws");
    const socket = new WebSocket(`${socketBase}${workflowBasePath}/events`);
    workflowSocket = socket;
    socket.addEventListener("message", (message) => {
      try {
        handleWorkflowEvent(JSON.parse(message.data));
      } catch (error) {
        workflowError = `Could not read workflow update: ${error.message}`;
        if (root) render(root, cachedRecords, cachedError);
      }
    });
    socket.addEventListener("error", () => {
      if (!workflow) workflowError = "Live workflow updates are unavailable. Check that the local workflow service is running.";
      if (root) render(root, cachedRecords, cachedError);
    });
    socket.addEventListener("open", () => {
      if (root) render(root, cachedRecords, cachedError);
    });
    socket.addEventListener("close", () => {
      if (workflowSocket === socket) workflowSocket = null;
      if (root) render(root, cachedRecords, cachedError);
    });
  }

  async function loadWorkflow() {
    try {
      const response = await fetch(`${HTTP_BASE}${workflowBasePath}/state`);
      const data = await response.json();
      if (!response.ok || data.ok === false) {
        throw new Error(data.error || `Workflow service returned HTTP ${response.status}`);
      }
      const workflows = data.workflows || [];
      const latest = workflows[workflows.length - 1] || null;
      workflow = (clearFinishedOnMount && latest && latest.status !== "Running") ? null : latest;
      if (workflow?.case?.id != null) selectedCaseId = String(workflow.case.id);
      else if (clearFinishedOnMount) selectedCaseId = "";
      availableStages = data.stages || [];
      if (root) render(root, cachedRecords, cachedError);
    } catch (error) {
      workflowError = error.message || "Could not load workflow state.";
      if (root) render(root, cachedRecords, cachedError);
    }
  }

  async function startWorkflow() {
    if (workflowBusy || !selectedCaseId) return;
    workflowBusy = true;
    workflowError = "";
    if (root) render(root, cachedRecords, cachedError);
    try {
      const response = await fetch(`${HTTP_BASE}${workflowBasePath}/start`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ case_id: selectedCaseId }),
      });
      const data = await response.json();
      if (!response.ok || !data.ok) {
        throw new Error(data.error || `Workflow could not start (HTTP ${response.status})`);
      }
      updateWorkflow(data.workflow);
      await loadRecords();
    } catch (error) {
      workflowError = error.message || "Could not start the court workflow.";
    } finally {
      workflowBusy = false;
      if (root) render(root, cachedRecords, cachedError);
    }
  }

  async function loadRecords() {
    const target = root;
    const version = requestVersion;
    if (!target) return;
    try {
      const records = await fetchCourtRecords(tauriCommand, httpCasesPath);
      if (root && requestVersion === version) {
        cachedRecords = records;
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
      loadWorkflow();
      connectWorkflowEvents();
    }
  }

  function unmount() {
    if (root) {
      root = null;
      requestVersion += 1;
      if (clearFinishedOnMount && (!workflow || workflow.status !== "Running")) {
        workflow = null;
        workflowError = "";
        selectedCaseId = "";
      }
      if (workflowSocket) {
        workflowSocket.close();
        workflowSocket = null;
      }
    }
  }

  return { mount, unmount, loadRecords };
}

export const TptyCourtTableUI = createCourtWorkflowUI({
  idPrefix: "tirupati",
  title: "Tirupati court workflow",
  ariaLabel: "Tirupati court case workflow",
  tauriCommand: "get_tpty_court_cases",
  httpCasesPath: "/tpty/court-cases",
  workflowBasePath: "/tirupati/workflow",
  clearFinishedOnMount: true,
});

export const TirupatiWorkflowUI = TptyCourtTableUI;

export const HighCourtTableUI = createCourtWorkflowUI({
  idPrefix: "high-court",
  title: "High Court workflow",
  ariaLabel: "High Court case workflow",
  tauriCommand: "get_high_court_cases",
  httpCasesPath: "/high-court/court-cases",
  workflowBasePath: "/high-court/workflow",
  clearFinishedOnMount: true,
});
