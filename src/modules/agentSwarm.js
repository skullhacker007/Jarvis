// =============================================================
// JARVIS AGENT MODE — DYNAMIC SWARM TOPOLOGY & PAPERCLIP HUD
// =============================================================
// 100% live data from Native Rust Swarm Engine via Tauri IPC.
// Zero external HTTP server dependency. Preserves the exact orbital UI
// and 7-category dock while enabling live heartbeats, task dispatch,
// approval gates, budgets, and real system discovery.
// =============================================================

import { HighCourtTableUI, TptyCourtTableUI } from "./tirupatiWorkflow.js";
import { escapeHtml, getTauriInvoke } from "./tauriBridge.js";

const CATEGORY_META = [
  { key: "departments", label: "Departments" },
  { key: "agents", label: "AI Agents" },
  { key: "skills", label: "Skills" },
  { key: "integrations", label: "Integrations" },
  { key: "mcpServers", label: "MCP Servers" },
  { key: "mcpTools", label: "MCP Tools" },
  { key: "resources", label: "Resources" },
];

function createBotGlyphSvg(color) {
  return `
    <svg viewBox="0 0 32 32" class="swarm-bot-svg" aria-hidden="true">
      <rect x="6" y="8" width="20" height="17" rx="7" fill="${color}" fill-opacity="0.22" stroke="${color}" stroke-width="1.8"/>
      <circle cx="12.5" cy="16" r="2.2" fill="#f8fafc"/>
      <circle cx="19.5" cy="16" r="2.2" fill="#f8fafc"/>
      <circle cx="12.5" cy="16" r="1.0" fill="#030712"/>
      <circle cx="19.5" cy="16" r="1.0" fill="#030712"/>
      <line x1="13" y1="21" x2="19" y2="21" stroke="#f8fafc" stroke-width="1.5" stroke-linecap="round"/>
    </svg>
  `;
}

export const AgentSwarmUI = (() => {
  let rootEl = null;
  let initialized = false;
  let pollTimer = null;

  let state = {
    connected: false,
    generatedAt: null,
    totals: {
      departments: 0,
      agents: 0,
      skills: 0,
      integrations: 0,
      mcpServers: 0,
      mcpTools: 0,
      resources: 0,
    },
    departments: [],
    agents: [],
    skills: [],
    integrations: [],
    mcpServers: [],
    mcpTools: [],
    resources: [],
    tasks: [],
    approvals: [],
    activity: [],
  };

  let activeCategory = "departments";
  let selectedDeptId = null;
  let selectedAgentId = null;
  let highlightedDeptId = null;
  let highlightedAgentId = null;
  let drawerOpen = false;
  let searchQuery = "";
  let drawerSubView = "catalog"; // "catalog" | "ops" (Tasks, Approvals, Activity)
  let dispatchBusy = false;
  let isLoading = true;
  let inFlightFetch = null;

  async function fetchLiveState(forceRefresh = false) {
    if (inFlightFetch) {
      return inFlightFetch;
    }
    isLoading = true;
    if (!state.connected) render();

    inFlightFetch = (async () => {
      let data = null;
      const nativeInvoke = getTauriInvoke();
      if (nativeInvoke) {
        try {
          data = await nativeInvoke("swarm_get_state", { refresh: Boolean(forceRefresh) });
        } catch (ipcErr) {
          console.warn("[AgentSwarm] swarm_get_state IPC error:", ipcErr);
          data = null;
        }
      }

      isLoading = false;
      if (data && data.ok) {
        state = {
          connected: true,
          generatedAt: data.generatedAt || null,
          totals: data.totals || state.totals,
          departments: data.departments || [],
          agents: data.agents || [],
          skills: data.skills || [],
          integrations: data.integrations || [],
          mcpServers: data.mcpServers || [],
          mcpTools: data.mcpTools || [],
          resources: data.resources || [],
          tasks: data.tasks || [],
          approvals: data.approvals || [],
          activity: data.activity || [],
        };
        render();
      } else {
        if (state.connected) {
          state.connected = false;
        }
        render();
      }
    })();

    try {
      await inFlightFetch;
    } finally {
      inFlightFetch = null;
    }
  }

  async function triggerHeartbeat() {
    const nativeInvoke = getTauriInvoke();
    if (nativeInvoke) {
      await nativeInvoke("swarm_heartbeat").catch((err) => {
        console.warn("[AgentSwarm] swarm_heartbeat IPC error:", err);
      });
    }
    await fetchLiveState(true);
  }

  async function dispatchTask(title, requiresApproval = false) {
    if (!title.trim() || dispatchBusy) return;
    dispatchBusy = true;
    render();
    const nativeInvoke = getTauriInvoke();
    if (nativeInvoke) {
      await nativeInvoke("swarm_dispatch_task", {
        title: title.trim(),
        deptId: selectedDeptId || "ai_auto",
        agentId: selectedAgentId || null,
        requiresApproval,
      }).catch((err) => {
        console.warn("[AgentSwarm] swarm_dispatch_task IPC error:", err);
      });
    }
    await fetchLiveState(false);
    dispatchBusy = false;
    render();
  }

  async function resolveApproval(approvalId, decision) {
    const nativeInvoke = getTauriInvoke();
    if (nativeInvoke) {
      await nativeInvoke("swarm_resolve_approval", {
        approvalId,
        decision,
        note: "",
      }).catch((err) => {
        console.warn("[AgentSwarm] swarm_resolve_approval IPC error:", err);
      });
    }
    await fetchLiveState(false);
  }

  function polarToPercent(cx, cy, radius, angleDeg) {
    const rad = (angleDeg * Math.PI) / 180;
    return {
      x: cx + Math.cos(rad) * radius,
      y: cy + Math.sin(rad) * radius,
    };
  }

  function buildOrbitalMarkup() {
    const cx = 500;
    const cy = 500;
    const rDept = 188;
    const rAgent = 342;
    const rLabel = 435;
    const sectorDeg = 360 / Math.max(1, state.departments.length);

    const svgLines = [];
    const deptNodesHtml = [];
    const agentNodesHtml = [];
    const labelNodesHtml = [];

    state.departments.forEach((dept) => {
      const deptPos = polarToPercent(cx, cy, rDept, dept.angleDeg);
      const isSelectedDept = selectedDeptId === dept.id;

      deptNodesHtml.push(`
        <button
          type="button"
          class="swarm-dept-node ${isSelectedDept ? "is-selected" : ""}"
          data-dept-id="${escapeHtml(dept.id)}"
          style="left: ${(deptPos.x / 10).toFixed(2)}%; top: ${(deptPos.y / 10).toFixed(2)}%; --node-color: ${escapeHtml(dept.color)}; --node-glow: ${escapeHtml(dept.glow)};"
          title="${escapeHtml(dept.name)} · Lead: ${escapeHtml(dept.lead)} (${dept.agentCount} Agents)"
        >
          ${createBotGlyphSvg(escapeHtml(dept.color))}
        </button>
      `);

      const deptAgents = state.agents.filter((a) => a.deptId === dept.id);
      const maxSpread = Math.min(26, sectorDeg * 0.68);
      deptAgents.forEach((agent, idx) => {
        const offset = deptAgents.length <= 1
          ? 0
          : -maxSpread / 2 + (idx * maxSpread) / (deptAgents.length - 1);
        const agentAngle = dept.angleDeg + offset;
        const agentPos = polarToPercent(cx, cy, rAgent, agentAngle);
        const isSelectedAgent = selectedAgentId === agent.id;

        const isWorkingAgent = ["active", "working", "ready"].includes(String(agent.status || "").toLowerCase());
        const nodeColor = isWorkingAgent ? dept.color : "#64748b";
        const nodeGlow = isWorkingAgent ? dept.glow : "rgba(100, 116, 139, 0.25)";

        svgLines.push(`
          <line
            x1="${deptPos.x.toFixed(1)}" y1="${deptPos.y.toFixed(1)}"
            x2="${agentPos.x.toFixed(1)}" y2="${agentPos.y.toFixed(1)}"
            class="swarm-link swarm-link-agent ${isSelectedDept || isSelectedAgent ? "is-highlighted" : ""} ${isWorkingAgent ? "" : "is-inactive"}"
            data-dept="${escapeHtml(dept.id)}"
            data-agent="${escapeHtml(agent.id)}"
            stroke="${escapeHtml(nodeColor)}"
          />
        `);

        agentNodesHtml.push(`
          <button
            type="button"
            class="swarm-agent-node ${isSelectedAgent ? "is-selected" : ""} ${isWorkingAgent ? "" : "is-inactive"}"
            data-agent-id="${escapeHtml(agent.id)}"
            data-dept-id="${escapeHtml(dept.id)}"
            data-status="${escapeHtml(agent.status)}"
            style="left: ${(agentPos.x / 10).toFixed(2)}%; top: ${(agentPos.y / 10).toFixed(2)}%; --node-color: ${escapeHtml(nodeColor)}; --node-glow: ${escapeHtml(nodeGlow)};"
            title="${escapeHtml(agent.name)} (${escapeHtml(dept.name)}) · ${escapeHtml(agent.status).toUpperCase()} · ${agent.tokensUsed} tok"
          >
            ${createBotGlyphSvg(escapeHtml(nodeColor))}
          </button>
        `);
      });

      const labelPos = polarToPercent(cx, cy, rLabel, dept.angleDeg);
      labelNodesHtml.push(`
        <button
          type="button"
          class="swarm-dept-label ${isSelectedDept ? "is-selected" : ""}"
          data-dept-id="${escapeHtml(dept.id)}"
          style="left: ${(labelPos.x / 10).toFixed(2)}%; top: ${(labelPos.y / 10).toFixed(2)}%; --node-color: ${escapeHtml(dept.color)};"
        >
          <span class="swarm-dept-dot"></span>
          <span class="swarm-dept-text">${escapeHtml(dept.name)}</span>
        </button>
      `);
    });

    return `
      <div class="agent-swarm-orbital" id="agent-swarm-orbital">
        <svg class="agent-swarm-svg" viewBox="0 0 1000 1000" aria-hidden="true">
          <circle cx="500" cy="500" r="${rDept}" class="swarm-orbit-guide" />
          <circle cx="500" cy="500" r="${rAgent}" class="swarm-orbit-guide swarm-orbit-guide-outer" />
          ${svgLines.join("")}
        </svg>
        ${deptNodesHtml.join("")}
        ${agentNodesHtml.join("")}
        ${labelNodesHtml.join("")}
      </div>
    `;
  }

  function buildTopPillsMarkup() {
    const showLoader = !state.connected || isLoading || dispatchBusy;
    return `
      ${showLoader ? `<div class="swarm-cmd-loader" aria-label="Loading swarm"><span class="swarm-cmd-loader-bar"></span></div>` : ""}
      <button type="button" class="agent-swarm-total-pill" id="swarm-total-pill" title="Live System Totals (Click to Inspect)">
        <span class="swarm-live-dot" style="background: ${state.connected ? "#10b981" : "#eab308"}; box-shadow: 0 0 10px ${state.connected ? "#10b981" : "#eab308"};"></span>
        <span class="swarm-total-text">${state.totals.agents} AI Agents · ${state.totals.skills} Skills · ${state.totals.resources} Resources</span>
      </button>
    `;
  }

  function buildBottomDockMarkup() {
    const pills = CATEGORY_META.map((cat) => {
      const count = state.totals[cat.key] ?? 0;
      const isActive = drawerOpen && drawerSubView === "catalog" && activeCategory === cat.key;
      return `
        <button
          type="button"
          class="swarm-dock-pill ${isActive ? "active" : ""}"
          data-category="${cat.key}"
        >
          <span class="swarm-dock-label">${cat.label}</span>
          <span class="swarm-dock-count">${count}</span>
        </button>
      `;
    }).join("");

    return `
      <div class="agent-swarm-dock" id="agent-swarm-dock" role="toolbar" aria-label="Agent Swarm Categories">
        ${pills}
      </div>
    `;
  }

  function getFilteredItems() {
    const q = searchQuery.trim().toLowerCase();
    const list = state[activeCategory] || [];

    return list.filter((item) => {
      if (selectedDeptId && item.deptId && item.deptId !== selectedDeptId) {
        return false;
      }
      if (!q) return true;
      const haystack = [
        item.name,
        item.deptName,
        item.domain,
        item.category,
        item.description,
        item.kind,
        item.serverName,
        item.trigger,
        item.code,
        item.model,
        item.lead,
        item.path,
        item.status,
      ]
        .filter(Boolean)
        .join(" ")
        .toLowerCase();
      return haystack.includes(q);
    });
  }

  function ensureDefaultHighlight(items) {
    if (!drawerOpen || drawerSubView !== "catalog" || !Array.isArray(items) || items.length === 0) {
      return;
    }
    if (activeCategory === "departments") {
      if (!highlightedDeptId || !items.some((d) => d.id === highlightedDeptId)) {
        highlightedDeptId = items[0].id;
      }
    } else if (activeCategory === "agents") {
      if (!highlightedAgentId || !items.some((a) => a.id === highlightedAgentId)) {
        highlightedAgentId = items[0].id;
      }
    }
  }

  function scrollHighlightedIntoView() {
    const el = rootEl?.querySelector("#swarm-drawer-list .swarm-item-card.is-selected");
    el?.scrollIntoView({ block: "nearest", behavior: "smooth" });
  }

  function renderDrawerItem(item) {
    if (activeCategory === "departments") {
      const isHighlighted = highlightedDeptId === item.id;
      return `
        <div class="swarm-item-card ${isHighlighted ? "is-selected" : ""}" data-dept-id="${escapeHtml(item.id)}" role="button" tabindex="0" aria-pressed="${isHighlighted}" style="--item-accent: ${escapeHtml(item.color)};">
          <div class="swarm-item-head">
            <span class="swarm-item-dot" style="background: ${escapeHtml(item.color)};"></span>
            <span class="swarm-item-title">${escapeHtml(item.name)}</span>
            <span class="swarm-item-badge">Lead: ${escapeHtml(item.lead)}</span>
          </div>
          <div class="swarm-item-sub">${escapeHtml(item.domain)}</div>
          <div class="swarm-item-meta">${item.agentCount} Agents · ${item.skillQuota} Skills · ${item.resourceQuota} Resources · $${Number(item.spentUsd || 0).toFixed(4)} / $${Number(item.budgetUsd || 0).toFixed(0)}</div>
        </div>
      `;
    }
    if (activeCategory === "agents") {
      const isWorkingAgent = ["active", "working", "ready"].includes(String(item.status || "").toLowerCase());
      const statusDotColor = isWorkingAgent ? "#10b981" : "#64748b";
      const statusDotShadow = isWorkingAgent ? "box-shadow: 0 0 6px rgba(16, 185, 129, 0.7);" : "";
      const isHighlighted = highlightedAgentId === item.id || selectedAgentId === item.id;
      return `
        <div class="swarm-item-card ${isHighlighted ? "is-selected" : ""}" data-agent-id="${escapeHtml(item.id)}" data-dept-id="${escapeHtml(item.deptId)}" role="button" tabindex="0" aria-pressed="${isHighlighted}" style="--item-accent: ${escapeHtml(item.color)};">
          <div class="swarm-item-head">
            <span class="swarm-item-dot" style="background: ${statusDotColor}; ${statusDotShadow}"></span>
            <span class="swarm-item-title">${escapeHtml(item.name)}</span>
            <span class="swarm-item-badge">${escapeHtml(item.code)}</span>
          </div>
          <div class="swarm-item-sub">${escapeHtml(item.deptName)} · ${escapeHtml(item.model)}</div>
          <div class="swarm-item-meta">${escapeHtml(item.status).toUpperCase()} · ${item.tasksCompleted} tasks · ${item.tokensUsed} tok · ${escapeHtml(item.modulePath)}</div>
        </div>
      `;
    }
    if (activeCategory === "skills") {
      const cleanSource = String(item.source || "").replace(/^[A-Za-z]:[\\/].*$/g, "").trim();
      const metaText = cleanSource ? `${escapeHtml(item.kind)} · ${escapeHtml(cleanSource)}` : escapeHtml(item.kind);
      return `
        <div class="swarm-item-card" style="--item-accent: ${escapeHtml(item.color)};">
          <div class="swarm-item-head">
            <span class="swarm-item-dot" style="background: ${escapeHtml(item.color)};"></span>
            <span class="swarm-item-title">${escapeHtml(item.name)}</span>
            <span class="swarm-item-badge">${escapeHtml(item.trigger)}</span>
          </div>
          ${item.description ? `<div class="swarm-item-sub">${escapeHtml(item.description)}</div>` : ""}
          <div class="swarm-item-meta">${metaText}</div>
        </div>
      `;
    }
    if (activeCategory === "integrations") {
      const dotColor = item.status === "connected" ? "#10b981" : item.status === "unconfigured" ? "#eab308" : "#ef4444";
      const latTxt = item.latency_ms != null ? ` · ${item.latency_ms}ms` : "";
      return `
        <div class="swarm-item-card">
          <div class="swarm-item-head">
            <span class="swarm-item-dot" style="background: ${dotColor};"></span>
            <span class="swarm-item-title">${escapeHtml(item.name)}</span>
            <span class="swarm-item-badge">${escapeHtml(item.status).toUpperCase()}${latTxt}</span>
          </div>
          <div class="swarm-item-sub">${escapeHtml(item.description)}</div>
          <div class="swarm-item-meta">${escapeHtml(item.category)}</div>
        </div>
      `;
    }
    if (activeCategory === "mcpServers") {
      const dotColor = item.status === "online" ? "#10b981" : "#38bdf8";
      return `
        <div class="swarm-item-card">
          <div class="swarm-item-head">
            <span class="swarm-item-dot" style="background: ${dotColor};"></span>
            <span class="swarm-item-title">${escapeHtml(item.name)}</span>
            <span class="swarm-item-badge">${escapeHtml(item.transport)}</span>
          </div>
          <div class="swarm-item-sub">${escapeHtml(item.scope)}</div>
          <div class="swarm-item-meta">${item.toolCount} Tools · ${escapeHtml(item.status).toUpperCase()}</div>
        </div>
      `;
    }
    if (activeCategory === "mcpTools") {
      return `
        <div class="swarm-item-card">
          <div class="swarm-item-head">
            <span class="swarm-item-dot" style="background: #a78bfa;"></span>
            <span class="swarm-item-title">${escapeHtml(item.name)}</span>
            <span class="swarm-item-badge">${escapeHtml(item.transport)}</span>
          </div>
          <div class="swarm-item-meta">Server: ${escapeHtml(item.serverName)}</div>
        </div>
      `;
    }
    return `
      <div class="swarm-item-card" style="--item-accent: ${escapeHtml(item.color)};">
        <div class="swarm-item-head">
          <span class="swarm-item-dot" style="background: ${escapeHtml(item.color)};"></span>
          <span class="swarm-item-title">${escapeHtml(item.name)}</span>
          <span class="swarm-item-badge">${escapeHtml(item.deptName)}</span>
        </div>
        <div class="swarm-item-sub">${escapeHtml(item.path)}</div>
        <div class="swarm-item-meta">${escapeHtml(item.kind)}</div>
      </div>
    `;
  }

  function renderOpsView() {
    const pendingApprovals = state.approvals.filter((a) => a.status === "pending");
    return `
      <div class="swarm-drawer-search-row">
        <div style="display:flex; gap:6px;">
          <input
            type="text"
            class="swarm-drawer-search"
            id="swarm-brief-input"
            placeholder="Dispatch mission brief to ${escapeHtml(selectedDeptId || "strategy")}..."
            ${dispatchBusy ? "disabled" : ""}
          />
          <button type="button" class="swarm-drawer-tab active" id="swarm-dispatch-btn" ${dispatchBusy ? "disabled" : ""}>
            ${dispatchBusy ? "..." : "Run"}
          </button>
        </div>
        <div style="display:flex; gap:6px; justify-content:space-between; align-items:center;">
          <button type="button" class="swarm-drawer-tab" id="swarm-heartbeat-btn">Pulse Heartbeat</button>
          <button type="button" class="swarm-drawer-tab" id="swarm-gate-btn">Test Approval Gate</button>
        </div>
      </div>

      <div class="swarm-drawer-list" id="swarm-drawer-list">
        ${pendingApprovals.length ? pendingApprovals.map((apr) => `
          <div class="swarm-item-card" style="--item-accent: #f43f5e;">
            <div class="swarm-item-head">
              <span class="swarm-item-dot" style="background: #f43f5e;"></span>
              <span class="swarm-item-title">Approval Required</span>
              <span class="swarm-item-badge">${escapeHtml(apr.risk_level).toUpperCase()}</span>
            </div>
            <div class="swarm-item-sub">${escapeHtml(apr.action_summary)}</div>
            <div style="display:flex; gap:6px; margin-top:8px;">
              <button type="button" class="swarm-drawer-tab active swarm-apr-btn" data-apr-id="${escapeHtml(apr.id)}" data-decision="approve">Approve</button>
              <button type="button" class="swarm-drawer-tab swarm-apr-btn" data-apr-id="${escapeHtml(apr.id)}" data-decision="deny">Deny</button>
            </div>
          </div>
        `).join("") : ""}

        ${state.tasks.map((t) => `
          <div class="swarm-item-card">
            <div class="swarm-item-head">
              <span class="swarm-item-dot" style="background: ${t.status === "done" ? "#10b981" : t.status === "waiting_approval" ? "#f43f5e" : "#38bdf8"};"></span>
              <span class="swarm-item-title">${escapeHtml(t.title)}</span>
              <span class="swarm-item-badge">${escapeHtml(t.status)}</span>
            </div>
            ${t.result ? `<div class="swarm-item-sub">${escapeHtml(t.result)}</div>` : ""}
            <div class="swarm-item-meta">${escapeHtml(t.agent_id)} · ${t.tokens_used} tok · ${t.latency_ms}ms</div>
          </div>
        `).join("")}

        ${state.activity.slice(0, 15).map((act) => `
          <div class="swarm-item-card">
            <div class="swarm-item-head">
              <span class="swarm-item-dot" style="background: #94a3b8;"></span>
              <span class="swarm-item-title">${escapeHtml(act.event_type)}</span>
              <span class="swarm-item-badge">${escapeHtml(act.actor)}</span>
            </div>
            <div class="swarm-item-sub">${escapeHtml(act.message)}</div>
          </div>
        `).join("")}
      </div>
    `;
  }

  function buildDrawerMarkup() {
    if (!drawerOpen) return "";
    const meta = CATEGORY_META.find((c) => c.key === activeCategory) || CATEGORY_META[0];
    const items = getFilteredItems();
    ensureDefaultHighlight(items);
    const selectedAgent = state.agents.find((agent) => agent.id === selectedAgentId);
    const isLegalAgentView = drawerSubView === "catalog"
      && activeCategory === "agents"
      && selectedDeptId === "legal";
    const showHighCourtView = isLegalAgentView && selectedAgent?.code === "LEG-01";
    const showTptyCourtView = isLegalAgentView && selectedAgent?.code === "LEG-02";

    if (showHighCourtView || showTptyCourtView) {
      const title = showHighCourtView ? "High Court Case" : "Tirupati Court Case";
      const code = showHighCourtView ? "LEG-01" : "LEG-02";
      const panelId = showHighCourtView ? "high-court-table-panel" : "tpty-court-table-panel";
      const panelClass = showHighCourtView ? "tpty-court-table-panel high-court-table-panel" : "tpty-court-table-panel";
      const panelLabel = showHighCourtView ? "High Court case records" : "Tpty court case records";
      return `
        <aside class="agent-swarm-drawer tpty-court-detail-drawer" id="agent-swarm-drawer" aria-label="${title}">
          <div class="swarm-drawer-header">
            <div class="swarm-drawer-title-group">
              <span class="swarm-drawer-title">${title}</span>
              <span class="swarm-drawer-count">${code}</span>
            </div>
            <button type="button" class="swarm-drawer-close" id="swarm-drawer-close" aria-label="Close ${title}">×</button>
          </div>
          <section class="${panelClass}" id="${panelId}" aria-label="${panelLabel}"></section>
        </aside>
      `;
    }

    const tabsHtml = CATEGORY_META.map((cat) => `
      <button type="button" class="swarm-drawer-tab ${drawerSubView === "catalog" && cat.key === activeCategory ? "active" : ""}" data-category="${cat.key}">
        ${cat.label} <span>${state.totals[cat.key] ?? 0}</span>
      </button>
    `).join("");

    const opsTabHtml = `
      <button type="button" class="swarm-drawer-tab ${drawerSubView === "ops" ? "active" : ""}" id="swarm-ops-tab">
        Tasks & Ops <span>${state.tasks.length}</span>
      </button>
    `;

    const deptFilterBanner = selectedDeptId
      ? `<div class="swarm-filter-chip">
           <span>Filtered: ${escapeHtml(state.departments.find((d) => d.id === selectedDeptId)?.name || selectedDeptId)}</span>
           <button type="button" id="swarm-clear-dept-filter" title="Clear department filter">×</button>
         </div>`
      : "";

    const bodyHtml = drawerSubView === "ops"
      ? renderOpsView()
      : `
        <div class="swarm-drawer-search-row">
          <input
            type="text"
            class="swarm-drawer-search"
            id="swarm-drawer-search"
            placeholder="Filter ${meta.label.toLowerCase()}..."
            value="${escapeHtml(searchQuery)}"
          />
          ${deptFilterBanner}
        </div>

        <div class="swarm-drawer-list" id="swarm-drawer-list">
          ${items.length ? items.map(renderDrawerItem).join("") : `<div class="swarm-empty-state">${state.connected ? `No matching ${meta.label.toLowerCase()}` : "Loading Native Swarm Engine..."}</div>`}
        </div>
      `;

    return `
      <aside class="agent-swarm-drawer" id="agent-swarm-drawer" aria-label="Swarm Inventory Inspector">
        <div class="swarm-drawer-header">
          <div class="swarm-drawer-title-group">
            <span class="swarm-drawer-title">${drawerSubView === "ops" ? "Swarm Operations" : meta.label}</span>
            <span class="swarm-drawer-count">${drawerSubView === "ops" ? `${state.tasks.length} tasks` : `${items.length} / ${state.totals[meta.key] ?? 0}`}</span>
          </div>
          <button type="button" class="swarm-drawer-close" id="swarm-drawer-close" aria-label="Close Inspector">×</button>
        </div>

        <div class="swarm-drawer-tabs">${tabsHtml}${opsTabHtml}</div>

        ${bodyHtml}
      </aside>
    `;
  }

  function render() {
    if (!rootEl) return;
    // Preserve focus & selection if user is typing in search/brief input
    const activeId = document.activeElement?.id;
    const selStart = document.activeElement?.selectionStart;

    rootEl.innerHTML = `
      ${buildTopPillsMarkup()}
      ${buildOrbitalMarkup()}
      ${buildBottomDockMarkup()}
      ${buildDrawerMarkup()}
    `;
    bindEvents();

    const courtTableRoot = rootEl.querySelector("#tpty-court-table-panel");
    const highCourtTableRoot = rootEl.querySelector("#high-court-table-panel");
    const stageEl = rootEl.closest(".agent-mode-stage");
    stageEl?.classList.toggle("tpty-court-active", Boolean(courtTableRoot || highCourtTableRoot));
    stageEl?.classList.toggle("has-drawer-open", Boolean(drawerOpen));
    if (courtTableRoot) {
      TptyCourtTableUI.mount(courtTableRoot);
    } else {
      TptyCourtTableUI.unmount();
    }
    if (highCourtTableRoot) {
      HighCourtTableUI.mount(highCourtTableRoot);
    } else {
      HighCourtTableUI.unmount();
    }

    if (activeId && (activeId === "swarm-drawer-search" || activeId === "swarm-brief-input")) {
      const el = rootEl.querySelector(`#${activeId}`);
      if (el) {
        el.focus();
        if (typeof selStart === "number") el.setSelectionRange(selStart, selStart);
      }
    }
  }

  function getHighlightItems() {
    if (!drawerOpen || drawerSubView !== "catalog") return [];
    if (activeCategory !== "departments" && activeCategory !== "agents") return [];
    const items = getFilteredItems();
    ensureDefaultHighlight(items);
    return items;
  }

  function stepHighlight(delta) {
    const items = getHighlightItems();
    if (!items.length) return null;
    const currentId = activeCategory === "departments" ? highlightedDeptId : highlightedAgentId;
    const curIdx = Math.max(0, items.findIndex((item) => item.id === currentId));
    const nextIdx = Math.max(0, Math.min(items.length - 1, curIdx + delta));
    const target = items[nextIdx];
    if (activeCategory === "departments") {
      highlightedDeptId = target.id;
    } else {
      highlightedAgentId = target.id;
    }
    render();
    scrollHighlightedIntoView();
    return target;
  }

  function highlightByIndex(oneBasedIndex) {
    const items = getHighlightItems();
    if (!items.length) return { ok: false, total: 0, item: null };
    const idx = Number(oneBasedIndex) - 1;
    if (!Number.isInteger(idx) || idx < 0 || idx >= items.length) {
      return { ok: false, total: items.length, item: null };
    }
    const target = items[idx];
    if (activeCategory === "departments") {
      highlightedDeptId = target.id;
    } else {
      highlightedAgentId = target.id;
    }
    render();
    scrollHighlightedIntoView();
    return { ok: true, total: items.length, item: target };
  }

  function openHighlighted() {
    const items = getHighlightItems();
    if (!items.length) return null;
    const currentId = activeCategory === "departments" ? highlightedDeptId : highlightedAgentId;
    const target = items.find((item) => item.id === currentId) || items[0];
    if (!target) return null;
    if (activeCategory === "departments") {
      selectedDeptId = target.id;
      highlightedDeptId = target.id;
      selectedAgentId = null;
      highlightedAgentId = null;
      activeCategory = "agents";
      drawerSubView = "catalog";
      drawerOpen = true;
      render();
      return { type: "department", item: target };
    }
    selectedAgentId = target.id;
    highlightedAgentId = target.id;
    selectedDeptId = target.deptId || selectedDeptId;
    activeCategory = "agents";
    drawerSubView = "catalog";
    drawerOpen = true;
    render();
    return { type: "agent", item: target };
  }

  function bindDrawerListEvents() {
    if (!rootEl) return;
    rootEl.querySelectorAll(".swarm-item-card[data-dept-id]:not([data-agent-id])").forEach((el) => {
      const openDept = () => {
        const deptId = el.getAttribute("data-dept-id");
        selectedDeptId = deptId;
        highlightedDeptId = deptId;
        selectedAgentId = null;
        highlightedAgentId = null;
        activeCategory = "agents";
        drawerSubView = "catalog";
        drawerOpen = true;
        render();
      };
      el.addEventListener("click", openDept);
      el.addEventListener("keydown", (event) => {
        if (event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          openDept();
        }
      });
    });

    rootEl.querySelectorAll(".swarm-item-card[data-agent-id]").forEach((el) => {
      const selectAgent = () => {
        const agentId = el.getAttribute("data-agent-id");
        selectedAgentId = agentId;
        highlightedAgentId = agentId;
        selectedDeptId = el.getAttribute("data-dept-id");
        activeCategory = "agents";
        drawerSubView = "catalog";
        drawerOpen = true;
        render();
      };
      el.addEventListener("click", selectAgent);
      el.addEventListener("keydown", (event) => {
        if (event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          selectAgent();
        }
      });
    });
  }

  function bindEvents() {
    if (!rootEl) return;

    rootEl.querySelector("#swarm-cmd-pill")?.addEventListener("click", () => {
      if (drawerOpen && drawerSubView === "ops") {
        drawerOpen = false;
      } else {
        drawerOpen = true;
        drawerSubView = "ops";
      }
      render();
    });

    rootEl.querySelector("#swarm-total-pill")?.addEventListener("click", () => {
      drawerOpen = true;
      drawerSubView = "catalog";
      activeCategory = "agents";
      selectedDeptId = null;
      fetchLiveState(true);
      render();
    });

    rootEl.querySelectorAll(".swarm-dock-pill").forEach((btn) => {
      btn.addEventListener("click", () => {
        const cat = btn.getAttribute("data-category");
        if (drawerOpen && drawerSubView === "catalog" && activeCategory === cat) {
          drawerOpen = false;
        } else {
          activeCategory = cat;
          drawerSubView = "catalog";
          drawerOpen = true;
        }
        render();
      });
    });

    rootEl.querySelectorAll(".swarm-drawer-tab[data-category]").forEach((btn) => {
      btn.addEventListener("click", () => {
        activeCategory = btn.getAttribute("data-category");
        drawerSubView = "catalog";
        render();
      });
    });

    rootEl.querySelector("#swarm-ops-tab")?.addEventListener("click", () => {
      drawerSubView = "ops";
      render();
    });

    rootEl.querySelector("#swarm-drawer-close")?.addEventListener("click", () => {
      drawerOpen = false;
      render();
    });

    rootEl.querySelector("#swarm-clear-dept-filter")?.addEventListener("click", () => {
      selectedDeptId = null;
      selectedAgentId = null;
      render();
    });

    const searchInput = rootEl.querySelector("#swarm-drawer-search");
    if (searchInput) {
      searchInput.addEventListener("input", (e) => {
        searchQuery = e.target.value;
        const listEl = rootEl.querySelector("#swarm-drawer-list");
        const countEl = rootEl.querySelector(".swarm-drawer-count");
        const meta = CATEGORY_META.find((c) => c.key === activeCategory) || CATEGORY_META[0];
        const items = getFilteredItems();
        ensureDefaultHighlight(items);
        if (countEl) countEl.textContent = `${items.length} / ${state.totals[meta.key] ?? 0}`;
        if (listEl) {
          listEl.innerHTML = items.length
            ? items.map(renderDrawerItem).join("")
            : `<div class="swarm-empty-state">No matching ${meta.label.toLowerCase()}</div>`;
          bindDrawerListEvents();
        }
      });
    }

    rootEl.querySelector("#swarm-dispatch-btn")?.addEventListener("click", () => {
      const val = rootEl.querySelector("#swarm-brief-input")?.value || "";
      dispatchTask(val, false);
    });

    rootEl.querySelector("#swarm-brief-input")?.addEventListener("keydown", (e) => {
      if (e.key === "Enter") {
        dispatchTask(e.target.value || "", false);
      }
    });

    rootEl.querySelector("#swarm-heartbeat-btn")?.addEventListener("click", () => {
      triggerHeartbeat();
    });

    rootEl.querySelector("#swarm-gate-btn")?.addEventListener("click", () => {
      const val = rootEl.querySelector("#swarm-brief-input")?.value?.trim() || "Production deployment approval gate";
      dispatchTask(val, true);
    });

    rootEl.querySelectorAll(".swarm-apr-btn").forEach((btn) => {
      btn.addEventListener("click", () => {
        resolveApproval(btn.getAttribute("data-apr-id"), btn.getAttribute("data-decision"));
      });
    });

    rootEl.querySelectorAll(".swarm-dept-node, .swarm-dept-label").forEach((el) => {
      el.addEventListener("click", () => {
        const deptId = el.getAttribute("data-dept-id");
        selectedDeptId = selectedDeptId === deptId ? null : deptId;
        highlightedDeptId = selectedDeptId;
        selectedAgentId = null;
        highlightedAgentId = null;
        activeCategory = "agents";
        drawerSubView = "catalog";
        drawerOpen = true;
        render();
      });
    });

    rootEl.querySelectorAll(".swarm-agent-node").forEach((el) => {
      el.addEventListener("click", () => {
        const agentId = el.getAttribute("data-agent-id");
        selectedAgentId = agentId;
        highlightedAgentId = agentId;
        selectedDeptId = el.getAttribute("data-dept-id");
        activeCategory = "agents";
        drawerSubView = "catalog";
        drawerOpen = true;
        render();
      });
    });

    bindDrawerListEvents();

    rootEl.querySelector("#agent-swarm-drawer")?.addEventListener("keydown", (event) => {
      if (drawerSubView !== "catalog" || (activeCategory !== "departments" && activeCategory !== "agents")) return;
      if (event.key === "ArrowDown") {
        event.preventDefault();
        stepHighlight(1);
      } else if (event.key === "ArrowUp") {
        event.preventDefault();
        stepHighlight(-1);
      } else if (event.key === "Enter" && event.target?.id === "swarm-drawer-search") {
        event.preventDefault();
        openHighlighted();
      }
    });
  }

  function scheduleNextPoll() {
    if (pollTimer) clearTimeout(pollTimer);
    const delayMs = state.connected ? 5000 : 1000;
    pollTimer = setTimeout(async () => {
      if (!state.connected || document.body.classList.contains("agent-mode-active")) {
        await fetchLiveState(false);
      }
      scheduleNextPoll();
    }, delayMs);
  }

  function startPolling() {
    if (pollTimer) return;
    fetchLiveState(true).finally(() => {
      scheduleNextPoll();
    });
  }

  function init() {
    if (initialized) return;
    rootEl = document.getElementById("agent-swarm-hud");
    if (!rootEl) return;
    initialized = true;
    render();
    startPolling();

    window.addEventListener("jarvis:mode-changed", (e) => {
      if (e?.detail?.mode === "agent") {
        fetchLiveState(true);
      }
    });
  }

  return {
    init,
    refresh: () => fetchLiveState(true),
    heartbeat: triggerHeartbeat,
    dispatchTask,
    resolveApproval,
    getState: () => state,
    getTotals: () => ({ ...state.totals }),
    openCategory: (cat) => {
      if (CATEGORY_META.some((c) => c.key === cat)) {
        activeCategory = cat;
        drawerSubView = "catalog";
        drawerOpen = true;
        render();
      }
    },
    openOps: () => {
      drawerSubView = "ops";
      drawerOpen = true;
      render();
    },
    findDepartment: (query) => {
      const norm = String(query || "")
        .toLowerCase()
        .replace(/\b(?:department|dept)\b/g, "")
        .replace(/\s+/g, " ")
        .trim();
      if (!norm) return null;
      const aliasMap = { bizdev: "sales", "biz dev": "sales", cybersecurity: "security", ai: "ai_auto" };
      const resolved = aliasMap[norm] || norm;
      return (
        state.departments.find((d) => d.id.toLowerCase() === resolved || d.name.toLowerCase() === resolved) ||
        state.departments.find((d) => d.name.toLowerCase().includes(resolved) || (resolved.length >= 4 && resolved.includes(d.name.toLowerCase()))) ||
        null
      );
    },
    findAgent: (query) => {
      const norm = String(query || "")
        .toLowerCase()
        .replace(/\b(?:sub-?agent|agent)\b/g, "")
        .replace(/\b(?:tirupathi|thirupati|thirupathi|tripathi|tpty)\b/g, "tirupati")
        .replace(/\s+/g, " ")
        .trim();
      if (!norm) return null;
      return (
        state.agents.find(
          (a) =>
            String(a.code || "").toLowerCase() === norm ||
            String(a.id || "").toLowerCase() === norm ||
            String(a.name || "").toLowerCase() === norm ||
            String(a.modulePath || "").toLowerCase() === norm
        ) ||
        state.agents.find(
          (a) =>
            String(a.name || "").toLowerCase().includes(norm) ||
            (norm.length >= 4 && norm.includes(String(a.name || "").toLowerCase()))
        ) ||
        null
      );
    },
    selectDepartment: async (deptId) => {
      if (state.departments.length === 0) {
        await fetchLiveState(true);
      }
      const key = String(deptId || "").toLowerCase().trim();
      const target = state.departments.find(
        (d) => d.id.toLowerCase() === key || d.name.toLowerCase() === key
      );
      if (!target) return false;
      selectedDeptId = target.id;
      highlightedDeptId = target.id;
      selectedAgentId = null;
      highlightedAgentId = null;
      activeCategory = "agents";
      drawerSubView = "catalog";
      drawerOpen = true;
      render();
      return true;
    },
    selectAgent: async (agentKey) => {
      if (state.agents.length === 0) {
        await fetchLiveState(true);
      }
      const key = String(agentKey || "")
        .toLowerCase()
        .replace(/\b(?:sub-?agent|agent)\b/g, "")
        .replace(/\b(?:tirupathi|thirupati|thirupathi|tripathi|tpty)\b/g, "tirupati")
        .replace(/\s+/g, " ")
        .trim();
      const target =
        state.agents.find(
          (a) =>
            String(a.code || "").toLowerCase() === key ||
            String(a.id || "").toLowerCase() === key ||
            String(a.name || "").toLowerCase() === key ||
            String(a.modulePath || "").toLowerCase() === key
        ) ||
        state.agents.find(
          (a) =>
            String(a.name || "").toLowerCase().includes(key) ||
            (key.length >= 4 && key.includes(String(a.name || "").toLowerCase()))
        );
      if (!target) return false;
      selectedAgentId = target.id;
      highlightedAgentId = target.id;
      selectedDeptId = target.deptId || null;
      activeCategory = "agents";
      drawerSubView = "catalog";
      drawerOpen = true;
      render();
      return true;
    },
    isDrawerOpen: () => drawerOpen && drawerSubView === "catalog",
    getActiveCategory: () => activeCategory,
    stepHighlight,
    highlightByIndex,
    openHighlighted,
    clearFilter: () => {
      selectedDeptId = null;
      selectedAgentId = null;
      highlightedDeptId = null;
      highlightedAgentId = null;
      render();
    },
    closeDrawer: () => {
      drawerOpen = false;
      render();
    },
  };
})();
