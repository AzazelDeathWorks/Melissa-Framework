(() => {
  "use strict";

  // Extract session token from URL fragment and strip it immediately.
  function initToken() {
    const hash = window.location.hash || "";
    const match = hash.match(/token=([a-fA-F0-9]+)/);
    if (match) {
      const tok = match[1];
      sessionStorage.setItem("melissa_token", tok);
      history.replaceState(null, "", window.location.pathname + window.location.search);
      return tok;
    }
    return sessionStorage.getItem("melissa_token") || "";
  }

  const TOKEN = initToken();

  const state = {
    data: null,
    bootRequest: 0,
    taskRequest: 0,
    diffRequest: 0,
    undoRequest: 0,
    taskLimit: 30,
    draftWrites: Promise.resolve(),
    pendingDraft: null,
    editProviderConfig: null,
    fetchedModelsConfig: null,
    activeTab: "diff",
    toolsExpanded: false,
    searchQuery: "",
    searchHits: [],
    searchIndex: -1,
    currentTreePath: "",
    currentFile: null,
    fileRequest: 0,
    searchResults: null,
    diffData: null,
    undoChanges: null,
    undoPreview: null,
    stagePreview: null,
    selectedTaskDetail: null,
    editProviderIndex: null,
    fusionPlanner: null,
    fetchedModels: [],
    fetchedModelsTargetIndex: null,
    pendingApproval: null,
    draftTimer: null,
    acItems: [],
    acIndex: 0,
    acMode: null,
    sse: null,
  };

  const $ = (id) => document.getElementById(id);

  function escapeHtml(s) {
    return String(s ?? "")
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function toast(message, kind = "info") {
    const container = $("toast-container");
    const el = document.createElement("div");
    el.className = "toast " + kind;
    el.textContent = message;
    if (narrow.matches) container.replaceChildren();
    else if (container.children.length >= 3) container.firstElementChild.remove();
    container.appendChild(el);
    setTimeout(() => el.remove(), kind === "error" ? 6000 : 3200);
  }

  async function api(method, path, body = null) {
    const opts = {
      method,
      headers: {
        "X-Melissa-Token": TOKEN,
      },
    };
    if (body !== null) {
      opts.headers["Content-Type"] = "application/json";
      opts.body = JSON.stringify(body);
    }
    const res = await fetch(path, opts);
    let json = null;
    try {
      json = await res.json();
    } catch {
      throw new Error("Sunucu yanıtı çözümlenemedi (HTTP " + res.status + ").");
    }
    if (!res.ok || !json.ok) {
      const err = new Error(json.error || "İşlem başarısız (HTTP " + res.status + ").");
      err.kind = json.kind || "error";
      err.status = res.status;
      throw err;
    }
    return json.data;
  }

  function renderMarkdown(raw) {
    if (!raw) return "";
    const text = String(raw);
    const blocks = [];
    let last = 0;
    const fenceRe = /\x60\x60\x60([a-zA-Z0-9_+-]*)\n([\s\S]*?)\x60\x60\x60/g;
    let m;
    while ((m = fenceRe.exec(text)) !== null) {
      if (m.index > last) {
        blocks.push({ type: "text", content: text.slice(last, m.index) });
      }
      blocks.push({ type: "code", lang: m[1] || "text", content: m[2] });
      last = m.index + m[0].length;
    }
    if (last < text.length) {
      blocks.push({ type: "text", content: text.slice(last) });
    }

    return blocks
      .map((b) => {
        if (b.type === "code") {
          const encoded = btoa(unescape(encodeURIComponent(b.content)));
          return (
            '<pre><div class="code-head"><span>' +
            escapeHtml(b.lang) +
            '</span><button class="btn btn-ghost btn-xs copy-code-btn" data-code="' +
            encoded +
            '">Kopyala</button></div><code>' +
            escapeHtml(b.content) +
            "</code></pre>"
          );
        }
        return renderInlineMarkdown(b.content);
      })
      .join("");
  }

  function renderInlineMarkdown(text) {
    const lines = text.split("\n");
    let html = "";
    let inList = false;
    let para = [];

    const flushPara = () => {
      if (!para.length) return;
      html += "<p>" + formatInline(para.join("<br/>")) + "</p>";
      para = [];
    };
    const closeList = () => {
      if (inList) {
        html += "</ul>";
        inList = false;
      }
    };

    for (const line of lines) {
      const h = line.match(/^(#{1,3})\s+(.*)$/);
      if (h) {
        flushPara();
        closeList();
        const lvl = h[1].length;
        html += "<h" + lvl + ">" + formatInline(h[2]) + "</h" + lvl + ">";
        continue;
      }
      const li = line.match(/^\s*[-*]\s+(.*)$/);
      if (li) {
        flushPara();
        if (!inList) {
          html += "<ul>";
          inList = true;
        }
        html += "<li>" + formatInline(li[1]) + "</li>";
        continue;
      }
      if (line.trim() === "") {
        flushPara();
        closeList();
        continue;
      }
      closeList();
      para.push(line);
    }
    flushPara();
    closeList();
    return html;
  }

  function formatInline(raw) {
    let s = escapeHtml(raw);
    s = s.replace(/\x60([^\x60]+)\x60/g, "<code>$1</code>");
    s = s.replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>");
    s = s.replace(/\*([^*]+)\*/g, "<em>$1</em>");
    return s;
  }

  function formatBytes(bytes) {
    if (bytes == null) return "bilinmiyor";
    if (bytes < 1024) return bytes + " B";
    if (bytes < 1024 * 1024) return (bytes / 1024).toFixed(1) + " KiB";
    return (bytes / (1024 * 1024)).toFixed(1) + " MiB";
  }

  function formatUsd(micro) {
    if (micro == null) return "bilinmiyor";
    return "$" + (micro / 1_000_000).toFixed(4);
  }

  function shortPath(p) {
    if (!p) return "Proje seçilmedi";
    const parts = String(p).replace(/\\/g, "/").split("/").filter(Boolean);
    return parts.length > 2 ? ".../" + parts.slice(-2).join("/") : p;
  }

  // ---- Bootstrap & Render ----
  async function refreshBootstrap(silent = false) {
    const request = ++state.bootRequest;
    try {
      const data = await api("GET", "/api/bootstrap");
      if (request !== state.bootRequest) return;
      if (state.data?.workspace !== data.workspace) {
        agents.close();
        library.close();
        state.selectedTaskDetail = null;
        state.taskRequest++;
        state.fileRequest++;
        state.searchResults = null;
        state.currentFile = null;
        state.currentTreePath = "";
        $("files-content").replaceChildren();
        $("project-query").value = "";
        $("project-submit").disabled = false;
        if (state.activeTab === "files") loadFilesTab("");
      }
      if (state.pendingApproval && (data.active_conversation?.id !== state.pendingApproval.conversation_id ||
          data.active_conversation?.last_task !== state.pendingApproval.task_id)) {
        state.pendingApproval = null;
        closeModal("modal-approval");
      }
      state.data = data;
      renderAll();
      $("connection-warning").classList.toggle("hidden", !state.disconnected);
    } catch (e) {
      if (request !== state.bootRequest) return;
      $("connection-warning").classList.remove("hidden");
      if (!silent) toast(e.message, "error");
    }
  }

  function renderAll() {
    if (!state.data) return;
    renderTopbar();
    renderSidebar();
    renderBanners();
    renderPendingInteraction();
    renderProposalBar();
    renderMessages();
    renderQueue();
    renderComposerState();
    renderStatusTab();
    renderTasksTab();
  }

  function renderTopbar() {
    const d = state.data;
    $("version-pill").textContent = "v" + d.version;
    $("workspace-label").textContent = shortPath(d.workspace);
    $("workspace-label").title = d.workspace || "Çalışma klasörü seç";

    const ind = $("model-indicator");
    ind.className = "model-indicator";
    if (d.active_job) {
      ind.classList.add("running");
    } else if (d.settings) {
      ind.classList.add("ready");
    }
    $("model-label").textContent = d.settings
      ? (d.settings.fusion_worker ? "Fusion · " : "") + d.settings.provider_id + " / " + d.settings.model
      : "Model yapılandır";

    const ctx = d.active_conversation && d.active_conversation.last_context;
    if (ctx && ctx.budget) {
      const used = ctx.budget.exact_input_tokens ?? ctx.budget.conservative_input_units ?? 0;
      const cap = Math.max(ctx.budget.input_budget_tokens || 1, 1);
      const pct = Math.min(100, Math.round((used * 100) / cap));
      const tokText =
        ctx.provider_input_tokens != null
          ? ctx.provider_input_tokens + " tok"
          : formatBytes(ctx.native_body_bytes);
      $("context-label").textContent = "Bağlam %" + pct + " · " + tokText;
    } else if (d.settings) {
      $("context-label").textContent = "Bağlam: " + d.settings.context_tokens.toLocaleString("tr-TR") + " cap";
    } else {
      $("context-label").textContent = "Bağlam: —";
    }

    const rss = d.resources && d.resources.sample && d.resources.sample.rss_bytes;
    $("sidebar-metrics").textContent = "RSS: " + formatBytes(rss);
  }

  function renderSidebar() {
    const d = state.data;
    const filter = ($("thread-filter").value || "").trim().toLowerCase();
    const list = $("conversation-list");
    const activeId = d.active_conversation && d.active_conversation.id;
    const items = (d.conversations || []).filter((c) => {
      if (!filter) return true;
      return (
        (c.title || "").toLowerCase().includes(filter) ||
        (c.model || "").toLowerCase().includes(filter)
      );
    });

    if (!items.length) {
      list.innerHTML = '<div class="muted-xs" style="padding:12px;text-align:center;">Kayıtlı konuşma yok.</div>';
      return;
    }

    list.innerHTML = items
      .map((c) => {
        const cls = c.id === activeId ? "conv-item active" : "conv-item";
        const badges = [];
        if (c.plan) badges.push('<span class="pill pill-amber">PLAN</span>');
        if (c.pending) badges.push('<span class="pill pill-danger">BELİRSİZ</span>');
        if (c.has_proposal) badges.push('<span class="pill pill-emerald">ÖNERİ</span>');
        return (
          '<div class="' + cls + '" data-conv-id="' + escapeHtml(c.id) + '">' +
          '<div class="conv-title">' + escapeHtml(c.title || "Yeni konuşma") + "</div>" +
          '<div class="conv-meta"><span>' + escapeHtml(c.model) + "</span><span>· " + c.message_count + " mesaj</span>" + badges.join("") + "</div>" +
          "</div>"
        );
      })
      .join("");
  }

  function renderBanners() {
    const d = state.data;
    const stack = $("banner-stack");
    const banners = [];
    if (!d.settings) {
      banners.push(
        '<div class="banner banner-info"><span>Başlamak için yerel modelini veya API sağlayıcını bağla.</span><button class="btn btn-primary btn-xs" id="banner-open-settings">Sağlayıcı Ekle</button></div>'
      );
    } else if (!d.preferences.api_consent) {
      banners.push(
        '<div class="banner banner-warn"><span>API kullanım onayı kapalı. Model çağrısı yapabilmek için onayı etkinleştir.</span><button class="btn btn-secondary btn-xs" id="banner-enable-consent">Onayla ve Aç</button></div>'
      );
    }
    if (d.active_conversation && d.active_conversation.pending) {
      banners.push(
        '<div class="banner banner-danger"><span>Önceki model çağrısının sonucu belirsiz (otomatik tekrar yapılmadı): ' +
          escapeHtml(d.active_conversation.pending) +
          '</span><button class="btn btn-secondary btn-xs" id="banner-new-conv">Yeni Konuşma</button></div>'
      );
    }
    stack.innerHTML = banners.join("");
    const btnSet = $("banner-open-settings");
    if (btnSet) btnSet.onclick = () => openSettingsModal();
    const btnCon = $("banner-enable-consent");
    if (btnCon) {
      btnCon.onclick = async () => {
        try {
          await api("POST", "/api/settings/consent", { api_consent: true });
          toast("API kullanım onayı açıldı.", "success");
          refreshBootstrap(true);
        } catch (e) {
          toast(e.message, "error");
        }
      };
    }
    const btnNew = $("banner-new-conv");
    if (btnNew) btnNew.onclick = () => createNewConversation();
  }

  function renderPendingInteraction() {
    const host = $("pending-interaction-host");
    const p = state.data && state.data.pending_interaction;
    if (!p) {
      host.classList.add("hidden");
      host.innerHTML = "";
      return;
    }
    host.classList.remove("hidden");
    let html = "";
    if (p.questions && p.questions.length) {
      for (const q of p.questions) {
        html +=
          '<div class="pending-q">' +
          '<div class="card-title">Melissa Soruyor (' + escapeHtml(p.task_id) + ")</div>" +
          '<div style="margin:6px 0;">' + escapeHtml(q.text || "Yanıtın nedir?") + "</div>" +
          '<div class="input-row">' +
          '<input class="input input-sm pending-answer-input" data-task="' + escapeHtml(p.task_id) + '" data-qid="' + escapeHtml(q.id) + '" placeholder="Yanıtını yaz..." />' +
          '<button class="btn btn-primary btn-sm pending-answer-btn" data-task="' + escapeHtml(p.task_id) + '" data-qid="' + escapeHtml(q.id) + '">Yanıtla</button>' +
          "</div></div>";
      }
    }
    if (p.pending_scope) {
      html +=
        '<div class="pending-scope">' +
        '<div class="card-title">Ek Çalışma Kapsamı Onayı İsteniyor</div>' +
        '<pre class="status-pre" style="margin:6px 0;">' + escapeHtml(JSON.stringify(p.pending_scope, null, 2)) + "</pre>" +
        '<button class="btn btn-emerald btn-sm" id="btn-approve-scope" data-task="' + escapeHtml(p.task_id) + '" data-digest="' + escapeHtml(p.pending_scope.digest || "") + '">Ek Kapsamı Onayla</button>' +
        "</div>";
    }
    host.innerHTML = html;
  }

  function renderProposalBar() {
    const bar = $("proposal-bar");
    const conv = state.data && state.data.active_conversation;
    if (!conv || !conv.proposal) {
      bar.classList.add("hidden");
      return;
    }
    bar.classList.remove("hidden");
    const files = (conv.proposal.paths || []).length;
    $("proposal-summary").textContent =
      (conv.proposal.goal || conv.proposal.summary || "Çalışma önerisi") +
      " (" + files + " dosya)";
  }

  // The Studio welcome art lives entirely on the device. No remote fonts or assets.
  let stopWave;
  function drawWave(canvas) {
    if (!window.ResizeObserver) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    let frame = 0,
      last = -100,
      start = performance.now();
    let ww = 0,
      h = 0;
    const noMotion = matchMedia("(prefers-reduced-motion:reduce)");
    function render(now) {
      const dx = Math.min(2, devicePixelRatio);
      if (ww !== canvas.offsetWidth || h !== canvas.offsetHeight) {
        ww = canvas.offsetWidth;
        h = canvas.offsetHeight;
        canvas.width = ww * dx;
        canvas.height = h * dx;
        ctx.scale(dx, dx);
      }
      const t = noMotion.matches ? 0 : (now - start) / 9500;
      ctx.clearRect(0, 0, ww, h);
      if (ww === 0) return;
      ctx.globalCompositeOperation = "lighter";
      for (let j = 0; j < 3; j++) {
        const g = ctx.createLinearGradient(0, 0, ww, 0);
        [
          "#4331dd00",
          "#7968ff",
          "#9762ff",
          "#615aff",
          "#458bff",
          "#765bf7",
          "#624dc800",
        ].forEach((s, i) =>
          g.addColorStop([0, 0.18, 0.35, 0.53, 0.72, 0.86, 1][i], s),
        );
        ctx.strokeStyle = g;
        for (let i = 0; i < 26; i++) {
          ctx.beginPath();
          const b = i / 26;
          ctx.lineWidth = i === 12 ? 1.25 : 0.67;
          ctx.globalAlpha =
            (0.06 + 0.18 * Math.sin(b * Math.PI)) * (j === 2 ? 0.42 : 1);
          for (let x = 0; x <= ww + 3; x += 4) {
            const p = x / ww,
              phase = Math.sin(6 * t + j) * 0.42;
            const y =
              h *
                (0.52 +
                  0.042 * Math.sin(11 * p + phase) +
                  Math.max(0, Math.sin(Math.PI * p)) ** 0.7 *
                    ((0.12 + 0.09 * b) *
                      Math.sin(12 * p + phase + b * 1.45 + j * 1.5) +
                      0.125 * Math.sin(7 * p - 1.3 * b + j + phase) -
                      0.058 * Math.sin(21 * p - b + j + phase))) +
              (b - 0.5) * h * 0.21;
            x ? ctx.lineTo(x, y) : ctx.moveTo(x, y);
          }
          ctx.stroke();
        }
      }
      for (let i = 1; i < 76; i++) {
        const x = (ww * ((i * 37) % 79)) / 79,
          y = h * (0.14 + (0.66 * ((i * 79) % 83)) / 83);
        ctx.fillStyle = i % 2 ? "#9893ff" : "#72a6fe";
        ctx.globalAlpha = 0.19 + 0.23 * (Math.sin(i + t * 7) + 1);
        ctx.beginPath();
        ctx.arc(x, y, i % 6 === 1 ? 1.12 : 0.57, 0, Math.PI * 2);
        ctx.fill();
      }
      ctx.globalAlpha = 1;
    }
    function animate(now) {
      if (now - last > 62 && !document.hidden) {
        render(now);
        last = now;
      }
      if (!noMotion.matches) frame = requestAnimationFrame(animate);
    }
    const ro = new ResizeObserver(() => render(performance.now()));
    ro.observe(canvas);
    animate(start);
    return () => {
      ro.disconnect();
      cancelAnimationFrame(frame);
    };
  }

  function renderMessages() {
    const list = $("messages-list");
    const d = state.data;
    const conv = d.active_conversation;
    const msgs = conv ? conv.messages || [] : [];
    const job = d.active_job;
    const notices = d.notices || [];

    if (!msgs.length && !job && !notices.length) {
      if (!list.querySelector(".welcome-card")) {
        list.innerHTML = `
          <div class="welcome-card">
            <canvas class="studio-wave" aria-hidden="true"></canvas>
            <div class="studio-kicker">MELISSA STUDIO</div>
            <h1 class="welcome-title">Bugün ne yapalım?</h1>
            <p class="welcome-sub"></p>
            <div class="starter-grid">
              <button class="starter-btn" data-prompt="Projenin mimarisini özetle. Önemli dosyaları satır numaralarıyla göster.">Projeyi incele<small>Dosyaları ve bağlantıları bul</small></button>
              <button class="starter-btn" data-action="plan">Bir plan oluştur<small>Yazma izni vermeden adımları gör</small></button>
              <button class="starter-btn" data-action="settings">Model seç<small>Yerel model, API veya Fusion</small></button>
              <button class="starter-btn" data-action="workspace">Proje aç<small>Cihazından bir klasör seç</small></button>
            </div>
          </div>`;
        stopWave = drawWave(list.querySelector("canvas"));
      }
      list.querySelector(".welcome-sub").textContent = d.workspace
        ? shortPath(d.workspace) + " · " + (d.settings?.model || "Model seçilmedi")
        : "Bir proje klasörü seçerek başla.";
      return;
    }
    stopWave?.();
    stopWave = null;

    // Map tool results by call_id so we attach them cleanly to tool calls.
    const toolResults = new Map();
    for (const m of msgs) {
      if (m.role === "tool" && m.call_id) {
        toolResults.set(m.call_id, m);
      }
    }

    const parts = [];
    for (const m of msgs) {
      if (m.role === "user") {
        const imgTag = m.images ? ' <span class="pill pill-muted">' + m.images + " görsel</span>" : "";
        parts.push(
          '<div class="msg msg-user">' +
          '<div class="msg-header"><span class="msg-role">Sen</span>' + imgTag + "</div>" +
          '<div class="msg-bubble">' + escapeHtml(m.text) + "</div>" +
          "</div>"
        );
      } else if (m.role === "assistant") {
        let toolsHtml = "";
        if (m.tool_calls && m.tool_calls.length) {
          toolsHtml = m.tool_calls
            .map((tc) => {
              const res = toolResults.get(tc.id);
              const badge = res
                ? res.is_error
                  ? '<span class="pill pill-danger">hata</span>'
                  : '<span class="pill pill-emerald">tamam</span>'
                : '<span class="pill pill-muted">çağrı</span>';
              const detailText =
                "Args:\n" + (tc.arguments || "{}") + (res ? "\n\nSonuç:\n" + (res.content || "") : "");
              const collapsed = state.toolsExpanded ? "" : " collapsed";
              return (
                '<div class="tool-card' + collapsed + '">' +
                '<div class="tool-head"><div class="tool-head-left"><span class="tool-name">' + escapeHtml(tc.name) + "</span>" + badge + '</div><span class="muted-xs">detay</span></div>' +
                '<div class="tool-detail">' + escapeHtml(detailText) + "</div>" +
                "</div>"
              );
            })
            .join("");
        }
        const usage = m.usage && (m.usage.input_tokens || m.usage.output_tokens)
          ? '<span class="muted-xs">· ' + (m.usage.input_tokens || 0) + " in / " + (m.usage.output_tokens || 0) + " out</span>"
          : "";
        parts.push(
          '<div class="msg msg-assistant">' +
          '<div class="msg-header"><span class="msg-role">Melissa</span>' + usage + "</div>" +
          (m.text ? '<div class="msg-bubble md">' + renderMarkdown(m.text) + "</div>" : "") +
          toolsHtml +
          "</div>"
        );
      }
    }

    for (const n of notices) {
      parts.push('<div class="msg-notice ' + escapeHtml(n.level) + '">' + escapeHtml(n.text) + "</div>");
    }

    if (job) {
      const liveTools = (job.live_tools || [])
        .map((t) => {
          const pillCls = t.state === "error" ? "pill-danger" : t.state === "running" ? "pill-amber" : "pill-emerald";
          const collapsed = state.toolsExpanded ? "" : " collapsed";
          return (
            '<div class="tool-card' + collapsed + '">' +
            '<div class="tool-head"><div class="tool-head-left"><span class="tool-name">' + escapeHtml(t.name) + '</span><span class="pill ' + pillCls + '">' + escapeHtml(t.state) + '</span></div><span class="muted-xs">canlı</span></div>' +
            '<div class="tool-detail">' + escapeHtml(t.detail || "") + "</div>" +
            "</div>"
          );
        })
        .join("");
      const label = job.kind === "execution" ? "Melissa · Görev Çalışıyor" : "Melissa · Yazıyor";
      parts.push(
        '<div class="msg msg-assistant" id="live-stream-msg">' +
        '<div class="msg-header"><span class="msg-role">' + label + '</span><span class="pill pill-amber">canlı</span></div>' +
        '<div class="msg-bubble md" id="live-stream-bubble">' +
        renderMarkdown(job.live_text || "") +
        '<span class="live-cursor"></span></div>' +
        '<div id="live-tools-wrap">' + liveTools + "</div>" +
        "</div>"
      );
    }

    list.innerHTML = parts.join("");
    if (state.searchQuery) applySearchHighlight();
    const scroll = $("messages-scroll");
    scroll.scrollTop = scroll.scrollHeight;
  }

  function renderQueue() {
    const strip = $("queue-strip");
    const q = (state.data && state.data.queue) || [];
    if (!q.length) {
      strip.classList.add("hidden");
      strip.innerHTML = "";
      return;
    }
    strip.classList.remove("hidden");
    strip.innerHTML =
      '<div class="card-row"><span class="muted-xs">Bekleyen Kuyruk (' + q.length + ')</span><button class="btn btn-ghost btn-xs" id="btn-clear-queue">Temizle</button></div>' +
      q
        .map(
          (item, i) =>
            '<div class="queue-item"><span>' +
            (i + 1) +
            ". " +
            escapeHtml(item) +
            '</span><button class="btn btn-ghost btn-xs queue-remove-btn" data-idx="' +
            i +
            '">Kaldır</button></div>'
        )
        .join("");
  }

  function renderComposerState() {
    const d = state.data;
    const conv = d.active_conversation;
    const busy = Boolean(d.active_job);
    const plan = Boolean(conv && conv.plan);

    $("btn-mode-chat").classList.toggle("active", !plan);
    $("btn-mode-plan").classList.toggle("active", plan);
    $("btn-mode-plan").classList.toggle("plan-on", plan);
    $("composer-card").classList.toggle("plan-active", plan);

    $("btn-stop").classList.toggle("hidden", !busy);
    $("btn-mode-chat").disabled = busy;
    $("btn-mode-plan").disabled = busy;
    $("btn-compact").disabled = busy;

    if (busy && d.active_job.kind === "execution") {
      $("btn-send").textContent = "Yönlendir / Yanıtla";
      $("composer-hint").textContent = "Görev çalışıyor · Esc durdur";
    } else if (busy) {
      $("btn-send").textContent = "Sıraya Ekle";
      $("composer-hint").textContent = "Yanıt akıyor · Enter sıraya ekler · Esc durdur";
    } else {
      $("btn-send").textContent = "Gönder";
      $("composer-hint").textContent = plan
        ? "PLAN modu (salt okunur) · Shift+Tab normal mod"
        : "Enter gönder · Shift+Enter satır";
    }

    // Never restore a stale snapshot over an input the user just cleared.
    const input = $("composer-input");
    const convId = conv ? conv.id : null;
    if (convId !== state.lastRenderedConvId) {
      state.lastRenderedConvId = convId;
      input.value = (conv && conv.draft) || "";
      autoResizeComposer();
    }
  }

  // ---- Right Inspector Tabs ----
  async function loadDiffTab() {
    if (!state.data) return;
    const el = $("diff-content");
    const request = ++state.diffRequest;
    state.undoRequest++;
    state.stagePreview = null;
    state.undoPreview = null;
    el.innerHTML = '<div class="muted-xs">Yükleniyor...</div>';
    try {
      const diffData = await api("GET", "/api/diff");
      if (state.diffRequest !== request) return;
      const undoData = diffData.stage || !diffData.task_id ? null :
        await api("GET", "/api/undo/changes?task_id=" + encodeURIComponent(diffData.task_id)).catch(e => ({ error: e.message }));
      if (state.diffRequest !== request) return;
      state.diffData = diffData;
      state.undoChanges = undoData;
      renderDiffTab();
    } catch (e) {
      if (state.diffRequest !== request) return;
      el.innerHTML = '<div class="msg-notice error">' + escapeHtml(e.message) + "</div>";
    }
  }

  function renderDiffLines(diffText) {
    if (!diffText || !diffText.trim()) {
      return '<div class="muted-xs">Gösterilecek değişiklik yok.</div>';
    }
    const lines = diffText.split("\n").slice(0, 600);
    return (
      '<div class="diff-block">' +
      lines
        .map((line) => {
          let cls = "diff-line";
          if (line.startsWith("+") && !line.startsWith("+++")) cls += " diff-add";
          else if (line.startsWith("-") && !line.startsWith("---")) cls += " diff-del";
          else if (line.startsWith("@@")) cls += " diff-hunk";
          return '<div class="' + cls + '">' + escapeHtml(line) + "</div>";
        })
        .join("") +
      "</div>"
    );
  }

  function stageCard(stage) {
    const apply = stage.step === "apply";
    const undo = stage.step === "undo";
    const heading = apply ? "Doğrulanmış çalışma kopyası" : undo ? "Ana projeye aktarıldı" :
      stage.step === "discarded" ? "Çalışma kopyası temizlendi" :
      stage.step === "undone" ? "Aktarım geri alındı" : stage.step === "reconcile" ?
      "Aktarım kesildi. Dosyaları kontrol et." : "Çalışma kopyası · " + stage.state;
    let html = '<section class="card stage-card"><div class="card-title">' + escapeHtml(heading) +
      '</div><code class="stage-path">' + escapeHtml(stage.origin) + '</code>';
    const review = state.stagePreview;
    if (review?.operation === "cleanup" && review.task_id === stage.task_id) {
      html += '<p class="muted-sm">Yalnız ayrı çalışma kopyası silinecek. Ana proje ve şifreli geçmiş korunacak.</p>' +
        '<code class="stage-path">' + escapeHtml(review.copy) + '</code>' +
        '<p>' + escapeHtml(review.file_count) + ' dosya · ' + escapeHtml(review.bytes) + ' bayt</p>' +
        (review.unapplied_changes ? '<div class="msg-notice error">Aktarılmamış değişiklikler kaybolacak.</div>' : '') +
        '<div class="stage-actions"><button class="btn btn-secondary btn-xs" id="stage-cancel">Vazgeç</button>' +
        '<button class="btn btn-danger btn-xs" id="stage-commit">Kopyayı kalıcı sil</button></div>';
    } else if (review && review.task_id === stage.task_id && review.operation === stage.step) {
      html += '<p class="muted-sm">Tüm değişiklikleri incele. Birden fazla dosyada işlem yarıda kalabilir.</p>';
      for (const change of review.changes) {
        html += '<div class="stage-file"><strong>' + escapeHtml(change.path) + '</strong>';
        for (const [side,label] of [["before","Önce"],["after","Sonra"]]) {
          if (change[side] === null) continue;
          html += '<div class="muted-xs">' + label + '</div><pre class="stage-' + side + '">' +
            escapeHtml(change[side]) + '</pre>';
        }
        html += "</div>";
      }
      html += '<div class="stage-actions"><button class="btn btn-secondary btn-xs" id="stage-cancel">Vazgeç</button>' +
        '<button class="btn btn-xs ' + (apply ? 'btn-primary' : 'btn-danger') + '" id="stage-commit">' +
        (apply ? "Onayla ve projeye aktar" : "Onayla ve geri al") + "</button></div>";
    } else if (apply || undo) {
      html += '<button class="btn btn-secondary btn-xs mt-10" id="stage-preview">' +
        (apply ? "Aktarımı incele" : "Geri almayı incele") + "</button>";
    }
    if (stage.can_cleanup && !review) {
      html += ' <button class="btn btn-secondary btn-xs mt-10" id="stage-cleanup">Kopyayı temizle</button>';
    }
    return html + "</section>";
  }

  async function reviewStage(button) {
    const stage = state.diffData?.stage;
    if (!stage || button.disabled) return;
    const request = ++state.undoRequest;
    const conversation_id = conversationId();
    const cleanup = button.id === "stage-cleanup" || state.stagePreview?.operation === "cleanup";
    const body = {conversation_id, task_id: stage.task_id, operation: cleanup ? "cleanup" : stage.step};
    if (button.id === "stage-cancel") {
      state.stagePreview = null;
      return renderDiffTab();
    }
    button.disabled = true;
    try {
      if (button.id === "stage-commit") {
        const review = state.stagePreview;
        if (!review || review.task_id !== body.task_id || review.operation !== body.operation ||
            review.conversation_id !== conversation_id) throw Error("İnceleme geçersiz. Listeyi yenile.");
        state.stagePreview = null;
        $("stage-cancel").disabled = true;
        state.committingStage = true;
        const result = await api("POST", "/api/stage/commit", {...body, review_digest: review.review_digest});
        if (result.replayed) toast("Bu işlem daha önce tamamlandı.");
        else toast(cleanup ? "Çalışma kopyası temizlendi." : stage.step === "apply" ? "Ana proje güncellendi." : "Aktarım geri alındı.", "success");
        return loadDiffTab();
      }
      const preview = await api("POST", "/api/stage/preview", body);
      if (request !== state.undoRequest || conversation_id !== conversationId()) return;
      if (preview.task_id !== body.task_id || preview.operation !== body.operation ||
          !preview.review_digest || preview.origin !== stage.origin || (cleanup ? !preview.copy : !preview.changes?.length)) {
        throw Error("İnceleme kaydı eşleşmedi.");
      }
      state.stagePreview = {...preview, conversation_id};
      renderDiffTab();
    } catch (e) {
      toast(e.message, "error");
      if (request === state.undoRequest) loadDiffTab();
    } finally {
      state.committingStage = false;
      button.disabled = false;
    }
  }

  function renderDiffTab() {
    const el = $("diff-content");
    const d = state.diffData;
    if (!d) {
      el.innerHTML = '<div class="muted-xs">Değişiklikleri görmek için Yenile’ye bas.</div>';
      return;
    }
    let html = d.stage ? stageCard(d.stage) : "";
    if (d.task_id && d.task_diff) {
      html +=
        '<div class="card"><div class="card-title">Görev Değişikliği (' + escapeHtml(d.task_id) + ")</div>" +
        '<pre class="status-pre mt-10">' + escapeHtml(JSON.stringify(d.task_diff, null, 2)) + "</pre></div>";
    }
    if (d.workspace_git_status) {
      html +=
        '<div class="card"><div class="card-title">Çalışma Alanı Git Durumu</div>' +
        '<pre class="status-pre mt-10">' + escapeHtml(d.workspace_git_status) + "</pre></div>";
    }
    html +=
      '<div class="card"><div class="card-title">Çalışma Alanı Unified Diff</div><div class="mt-10">' +
      renderDiffLines(d.workspace_git_diff) +
      "</div></div>";

    if (state.undoChanges?.error) {
      html += '<div class="msg-notice error">Geri alma kayıtları okunamadı. ' + escapeHtml(state.undoChanges.error) + '</div>';
    }
    const receipts =
      (state.undoChanges && (state.undoChanges.receipts || state.undoChanges.changes)) || [];
    if (receipts.length) {
      html += '<div class="card"><div class="card-title">Kontrollü Geri Alma (Makbuzlar)</div>';
      for (const r of receipts) {
        const rid = r.receipt_id || r.id || "";
        const files = (r.proposal && r.proposal.files ? r.proposal.files : [])
          .map((f) => f.before && f.before.path)
          .filter(Boolean)
          .join(", ") || "Dosya işlemi";
        html +=
          '<div class="provider-row mt-10"><div><div class="conv-title">' + escapeHtml(files) + '</div><div class="muted-xs">' + escapeHtml(rid) + '</div></div>' +
          '<button class="btn btn-secondary btn-xs undo-preview-btn" data-rid="' + escapeHtml(rid) + '">Önizle</button></div>';
      }
      if (state.undoPreview) {
        html +=
          '<div class="mt-10"><pre class="status-pre">' + escapeHtml(JSON.stringify(state.undoPreview, null, 2)) + "</pre>" +
          '<button class="btn btn-danger btn-xs mt-10" id="btn-confirm-undo">Geri Almayı Onayla ve Uygula</button></div>';
      }
      html += "</div>";
    }
    el.innerHTML = html;
  }

  async function searchProject() {
    const query = $("project-query").value.trim();
    if (!query) return loadFilesTab();
    const request = ++state.fileRequest;
    const el = $("files-content");
    state.currentFile = null;
    state.searchResults = null;
    $("project-submit").disabled = true;
    $("files-breadcrumb").textContent = "Yerel arama";
    el.textContent = "Proje dosyaları kontrol ediliyor…";
    try {
      const results = await api("POST", "/api/workspace/search", { query });
      if (request !== state.fileRequest) return;
      state.searchResults = results;
      renderSearchResults();
    } catch (error) {
      if (request === state.fileRequest) el.textContent = error.message;
    } finally {
      if (request === state.fileRequest) $("project-submit").disabled = false;
    }
  }

  function renderSearchResults() {
    const results = state.searchResults;
    if (!results) return;
    const el = $("files-content");
    const matches = results.hits.map(hit => `
      <button class="search-result" data-file="${escapeHtml(hit.path)}"
          data-line="${hit.line}" data-digest="${escapeHtml(hit.digest)}">
        <strong>${escapeHtml(hit.path)} · ${hit.path_only ? "Dosya adı" : "Satır " + hit.line}</strong>
        <code>${escapeHtml(hit.excerpt)}</code>
      </button>`).join("");
    el.innerHTML = `<div class="results-heading">
      <span>${results.indexed_files} dosyada ${results.hits.length}${results.truncated ? "+" : ""} sonuç</span>
      <button id="tree-back" class="btn btn-secondary btn-xs">Klasöre dön</button></div>` +
      (matches || '<div class="muted-sm">Eşleşen satır veya dosya adı yok.</div>');
  }

  function renderSource(f) {
    const ctx = f.context;
    const content = ctx ? ctx.lines.map((line, i) => {
      const n = i + ctx.start;
      return `<span class="source-line${n === ctx.line ? " match" : ""}"><b>${n}</b><code>${escapeHtml(line)}</code></span>`;
    }).join("") : f.binary ? "[İkili dosya · " + formatBytes(f.size) + "]" : escapeHtml(f.content);
    return `<div class="file-viewer mb-8">
      <div class="file-viewer-head"><span>${escapeHtml(f.path)}</span><div>
      <button class="btn btn-ghost btn-xs" id="btn-mention-file" data-path="${escapeHtml(f.path)}">@Ekle</button>
      <button class="btn btn-ghost btn-xs" id="btn-close-file" aria-label="Dosyayı kapat">✕</button></div></div>
      <pre class="file-viewer-body">${content}</pre>
      ${f.truncated ? '<small class="muted-sm">İlk 256 KiB gösteriliyor.</small>' : ""}
    </div>`;
  }

  async function loadFilesTab(path = state.currentTreePath) {
    const request = ++state.fileRequest;
    state.searchResults = null;
    $("project-submit").disabled = false;
    const el = $("files-content");
    el.innerHTML = '<div class="muted-xs">Yükleniyor...</div>';
    try {
      const data = await api("GET", "/api/workspace/tree?path=" + encodeURIComponent(path || ""));
      if (request !== state.fileRequest) return;
      state.currentTreePath = data.path || "";
      $("files-breadcrumb").textContent = data.workspace
        ? (data.path ? "/" + data.path : "/")
        : "Proje seçilmedi";
      let html = "";
      if (!data.workspace) {
        el.innerHTML = '<div class="muted-xs">Dosyaları görmek için üst çubuktan bir çalışma klasörü bağla.</div>';
        return;
      }
      if (state.currentFile) html += renderSource(state.currentFile);
      if (state.currentTreePath) {
        const parent = state.currentTreePath.split("/").slice(0, -1).join("/");
        html += '<div class="file-row" data-dir="' + escapeHtml(parent) + '"><span class="file-name">.. (Üst klasör)</span></div>';
      }
      for (const entry of data.entries || []) {
        if (entry.kind === "dir") {
          html +=
            '<div class="file-row" data-dir="' + escapeHtml(entry.path) + '">' +
            '<span class="file-name">▸ ' + escapeHtml(entry.name) + '/</span><span class="muted-xs">klasör</span></div>';
        } else {
          html +=
            '<div class="file-row" data-file="' + escapeHtml(entry.path) + '">' +
            '<span class="file-name">· ' + escapeHtml(entry.name) + '</span><span class="muted-xs">' + formatBytes(entry.size) + "</span></div>";
        }
      }
      el.innerHTML = html || '<div class="muted-xs">Klasör boş.</div>';
    } catch (e) {
      if (request !== state.fileRequest) return;
      el.innerHTML = '<div class="msg-notice error">' + escapeHtml(e.message) + "</div>";
    }
  }

  function renderStatusTab() {
    const el = $("status-content");
    const d = state.data;
    if (!d) return;
    const conv = d.active_conversation;
    const ctx = conv && conv.last_context;
    const sample = d.resources && d.resources.sample;

    let pct = 0;
    let budgetLines = '<div class="muted-xs">Henüz kaydedilmiş model isteği yok.</div>';
    if (ctx && ctx.budget) {
      const used = ctx.budget.exact_input_tokens ?? ctx.budget.conservative_input_units ?? 0;
      const cap = Math.max(ctx.budget.input_budget_tokens || 1, 1);
      pct = Math.min(100, Math.round((used * 100) / cap));
      budgetLines =
        '<div class="kv-grid">' +
        '<span class="kv-key">Sağlayıcı girdi token</span><span class="kv-val">' + (ctx.provider_input_tokens != null ? ctx.provider_input_tokens.toLocaleString("tr-TR") : "bilinmiyor") + "</span>" +
        '<span class="kv-key">Native JSON bayt</span><span class="kv-val">' + formatBytes(ctx.native_body_bytes) + "</span>" +
        '<span class="kv-key">Girdi bütçesi</span><span class="kv-val">' + ctx.budget.input_budget_tokens.toLocaleString("tr-TR") + "</span>" +
        '<span class="kv-key">Çıktı rezervi</span><span class="kv-val">' + ctx.reserved_output_tokens.toLocaleString("tr-TR") + "</span>" +
        '<span class="kv-key">Kalan üst-sınır</span><span class="kv-val">' + (ctx.budget.remaining_input_units != null ? ctx.budget.remaining_input_units.toLocaleString("tr-TR") : "bilinmiyor") + "</span>" +
        '<span class="kv-key">Maliyet</span><span class="kv-val">' + formatUsd(conv.cost_micro_usd) + "</span>" +
        "</div>";
    }

    const resHtml = sample
      ? '<div class="kv-grid">' +
        '<span class="kv-key">Kapsam</span><span class="kv-val">' + escapeHtml(d.resources.scope) + "</span>" +
        '<span class="kv-key">Anlık RSS</span><span class="kv-val">' + formatBytes(sample.rss_bytes) + "</span>" +
        '<span class="kv-key">Tepe RSS</span><span class="kv-val">' + formatBytes(sample.peak_rss_bytes) + "</span>" +
        '<span class="kv-key">CPU (user+sys)</span><span class="kv-val">' + (sample.cpu_ms != null ? sample.cpu_ms.toFixed(1) + " ms" : "bilinmiyor") + "</span>" +
        "</div>"
      : '<div class="muted-xs">Ölçüm yok.</div>';

    el.innerHTML =
      '<div class="card"><div class="card-row"><span class="card-title">Bağlam Bütçesi</span><span class="pill pill-accent">%' + pct + '</span></div>' +
      '<div class="meter-bar"><div class="meter-fill" style="width:' + pct + '%;"></div></div>' +
      budgetLines + "</div>" +
      '<div class="card"><div class="card-title mb-8">Host Süreç Kaynakları</div>' + resHtml + "</div>" +
      '<div class="card"><div class="card-title mb-8">Tam Durum Raporu (/status)</div><pre class="status-pre">' +
      escapeHtml((d.resources && d.resources.report) || "") + "</pre></div>";
  }

  const taskNames = {
    created: "Oluşturuldu", planned: "Planlandı", awaiting_approval: "Onay bekliyor",
    queued: "Sırada", leased: "Atandı", running: "Çalışıyor", verifying: "Doğrulanıyor",
    repairing: "Düzeltiliyor", outcome_unknown: "Sonuç belirsiz", needs_reconciliation: "İnceleme gerekli",
    blocked: "Engellendi", completed: "Tamamlandı", failed: "Başarısız",
    cancelled: "İptal edildi", timed_out: "Zaman aşımı", store_busy: "Kayıt meşgul"
  };

  function taskDetail(detail) {
    const t = detail.task;
    const budget = t.model_budget || {};
    const cost = budget.unknown_cost_requests || budget.unknown_requests
      ? "Kesinleşmedi" : formatUsd(budget.known_cost_micro_usd);
    const fields = [
      ["Görev kimliği", t.task_id], ["Proje", t.workspace],
      ["Durum", taskNames[t.state] || t.state], ["Sürüm", t.version],
      ["Model maliyeti", cost], ["Onay", t.approval?.pending ? "Bekliyor" : null],
    ];
    return `<article class="card task-summary">
      <button class="btn btn-ghost btn-xs task-close-btn">Kapat</button>
      <h3>${escapeHtml(t.goal)}</h3>
      <dl>${fields.filter(([,v]) => v != null).map(([k,v]) => `<dt>${k}</dt><dd>${escapeHtml(v)}</dd>`).join("")}</dl>
      <details><summary>Kaynak, bütçe ve olay kayıtları</summary>
        <pre class="status-pre">${escapeHtml(JSON.stringify(detail,null,2))}</pre>
      </details></article>`;
  }

  function renderTasksTab() {
    const el = $("tasks-content");
    const data = state.data?.tasks;
    const tasks = data?.tasks || [];
    $("task-count").textContent = data?.unavailable ? "—" : String(tasks.length);
    if (data?.unavailable) {
      el.textContent = "Görev deposu şu anda okunamıyor. Kaydı yenile.";
      return;
    }
    const q = $("task-filter").value.trim().toLocaleLowerCase("tr");
    const rows = tasks.filter(t => [t.task_id, t.goal, t.state, taskNames[t.state]]
      .some(s => String(s ?? "").toLocaleLowerCase("tr").includes(q)));
    let html = "";
    const detail = state.selectedTaskDetail;
    if (detail) {
      const row = rows.find(t => t.task_id === detail.task.task_id);
      if (row && ((row.state === detail.task.state && row.version === detail.task.version) || (row.state === "store_busy" && detail.task.live))) {
        html = taskDetail(detail);
      } else {
        state.selectedTaskDetail = null;
      }
    }
    if (!rows.length) html += '<p class="muted-sm">' + (tasks.length ? "Eşleşen görev yok." : "Henüz görev yok.") + "</p>";
    for (const t of rows.slice(0, state.taskLimit)) {
      const id = escapeHtml(t.task_id);
      const canResume = ["queued","blocked","running"].includes(t.state) && !state.data.active_job;
      const canCancel = ["created","planned","awaiting_approval","queued","blocked","running","store_busy"].includes(t.state);
      html += `<article class="task-row">
        <span class="pill pill-muted">${escapeHtml(taskNames[t.state] || t.state)}</span>
        <h3>${escapeHtml(t.goal || "Görev")}</h3><code>${id}</code>
        <div class="provider-actions">
          <button class="btn btn-secondary btn-xs task-inspect-btn" data-id="${id}">İncele</button>
          ${canResume ? `<button class="btn btn-ghost btn-xs task-resume-btn" data-id="${id}">Sürdür</button>` : ""}
          ${canCancel ? `<button class="btn btn-ghost btn-xs task-cancel-btn" data-id="${id}">İptal</button>` : ""}
        </div></article>`;
    }
    if (rows.length > state.taskLimit) html += '<button class="btn btn-secondary task-more-btn">Daha fazla göster</button>';
    el.innerHTML = html;
  }

  // ---- Actions ----
  function conversationId() {
    return state.data?.active_conversation?.id ?? null;
  }

  async function sendMessage(overrideText = null, queueOnly = false) {
    const input = $("composer-input");
    const original = input.value;
    const raw = (overrideText ?? original).trim();
    if (!raw || state.submitting) return;
    const conversation_id = conversationId();
    state.submitting = true;
    try {
      if (overrideText === null) {
        clearTimeout(state.draftTimer);
        state.pendingDraft = null;
        await state.draftWrites;
      }
      if (conversationId() !== conversation_id) throw new Error("Konuşma değişti. Mesaj gönderilmedi.");
      if (queueOnly) {
        await api("POST", "/api/chat/queue/add", {text: raw, conversation_id});
        toast("Mesaj kuyruğa eklendi.", "success");
      } else if (!raw.startsWith("/") || !await handleSlashCommand(raw, conversation_id)) {
        await api("POST", "/api/chat/send", {text: raw, conversation_id});
      }
      if (overrideText === null && conversationId() === conversation_id && input.value === original) {
        input.value = "";
        autoResizeComposer();
        saveDraft("");
      }
    } catch (e) {
      if (conversationId() === conversation_id) saveDraft(input.value);
      toast(e.message, "error");
    } finally {
      state.submitting = false;
    }
  }

  async function handleSlashCommand(raw, conversation_id = conversationId()) {
    const [cmd, ...rest] = raw.split(/\s+/);
    const arg = rest.join(" ").trim();
    switch (cmd) {
      case "/help":
        toast("Kısayollar: Ctrl+P palet · Ctrl+F ara · Ctrl+O araçlar · Shift+Tab plan · Esc durdur");
        openPalette();
        return true;
      case "/status":
        switchTab("status");
        refreshBootstrap(true);
        return true;
      case "/settings":
      case "/config":
      case "/model":
      case "/models":
        openSettingsModal();
        return true;
      case "/project":
        openWorkspaceModal();
        return true;
      case "/plan":
        if (!arg) {
          const cur = Boolean(state.data && state.data.active_conversation && state.data.active_conversation.plan);
          await setPlanMode(!cur);
          return true;
        }
        await api("POST", "/api/chat/send", { text: arg, plan: true, conversation_id });
        return true;
      case "/apply":
        await openApplyModal();
        return true;
      case "/new":
      case "/clear":
        await createNewConversation();
        return true;
      case "/diff":
      case "/undo":
        switchTab("diff");
        await loadDiffTab();
        return true;
      case "/search":
        openSearchBar();
        return true;
      case "/transcript":
        switchTab("tasks");
        copyTranscript();
        return true;
      case "/queue":
        if (arg) {
          await api("POST", "/api/chat/queue/add", { text: arg, conversation_id });
          toast("Kuyruğa eklendi.", "success");
        } else {
          toast("Bekleyen mesaj: " + ((state.data && state.data.queue && state.data.queue.length) || 0));
        }
        return true;
      case "/compact":
        await api("POST", "/api/chat/send", { text: "/compact", conversation_id });
        return true;
      case "/exit":
        await shutdownApp();
        return true;
      default:
        return false;
    }
  }

  async function setPlanMode(plan) {
    try {
      await api("POST", "/api/chat/mode", { plan });
      toast(plan ? "Plan modu açıldı (salt okunur)." : "Normal sohbet moduna geçildi.");
    } catch (e) {
      toast(e.message, "error");
    }
  }

  async function createNewConversation() {
    try {
      await flushDraft();
      await api("POST", "/api/chat/new", {});
      if (narrow.matches) showPanel("sidebar", false);
      await refreshBootstrap();
      toast("Yeni konuşma açıldı.", "success");
    } catch (e) {
      toast(e.message, "error");
    }
  }

  async function openApplyModal() {
    const prepare = $("btn-apply-proposal");
    if (prepare.disabled) return;
    prepare.disabled = true;
    try {
      await flushDraft();
      const contract = await api("POST", "/api/execution/prepare", {conversation_id: conversationId()});
      if (contract.conversation_id !== conversationId()) throw Error("Konuşma değişti. Öneriyi yeniden aç.");
      state.pendingApproval = contract;
      const paths = (contract.paths || []).map((p) => "<li><code>" + escapeHtml(p) + "</code></li>").join("");
      const checks = (contract.checks || [])
        .map((c) => "<li><code>" + escapeHtml(c.id + ": " + c.executable + " " + (c.argv || []).join(" ")) + "</code></li>")
        .join("");
      $("approval-body").innerHTML =
        '<div class="card"><div class="card-title">Görev ve çalışma klasörü</div><code>' +
        escapeHtml(contract.task_id) + "<br>" + escapeHtml(contract.workspace) +
        '</code><p class="muted-sm">' + escapeHtml(contract.summary || contract.goal) + "</p></div>" +
        (contract.separate_copy ? '<div class="msg-notice">Ajan ayrı kopyada çalışır. Ana projeye aktarım için Değişiklikler bölümünde ikinci onay gerekir.</div>' : "") +
        '<div class="card"><div class="card-title">İzin Verilen Yazma Dosyaları</div><ul>' + (paths || "<li>Yok (salt okunur)</li>") + "</ul></div>" +
        '<div class="card"><div class="card-title">Doğrulama Komutları</div><ul>' + (checks || "<li>Yok</li>") + "</ul></div>" +
        '<div class="card"><div class="card-title">Onay Özeti (Digest)</div><div class="muted-xs" style="font-family:var(--font-mono);word-break:break-all;">' +
        escapeHtml(contract.approval && contract.approval.digest) + "</div></div>";
      openModal("modal-approval");
    } catch (e) {
      toast(e.message, "error");
    } finally {
      prepare.disabled = false;
    }
  }

  async function shutdownApp() {
    try {
      await flushDraft();
      await api("POST", "/api/shutdown", {});
      toast("Melissa GUI kapatılıyor...", "info");
      if (state.sse) state.sse.close();
    } catch (e) {
      toast(e.message, "error");
    }
  }

  function flushDraft() {
    clearTimeout(state.draftTimer);
    const pending = state.pendingDraft;
    if (!pending) return state.draftWrites;
    state.pendingDraft = null;
    // Preserve the order of keystrokes even when a disk write is slow.
    const write = state.draftWrites.then(() => api("POST", "/api/chat/draft", pending));
    state.draftWrites = write.catch(() => {});
    return write;
  }

  function saveDraft(val) {
    clearTimeout(state.draftTimer);
    const conversation_id = conversationId();
    if (!conversation_id) return;
    state.pendingDraft = { conversation_id, draft: val };
    state.draftTimer = setTimeout(() => {
      flushDraft().catch(e => toast("Taslak kaydedilemedi. " + e.message, "error"));
    }, 350);
  }

  function autoResizeComposer() {
    const el = $("composer-input");
    el.style.height = "auto";
    el.style.height = Math.min(200, Math.max(36, el.scrollHeight)) + "px";
  }

  // One actor at a time. A revision belongs to one host project, including
  // when the same directory name is reused for a different checkout.
  const agents = (() => {
    const panel = $("agent-panel");
    const content = $("agent-content");
    const history = $("agent-history");
    const esc = escapeHtml;
    const date = ms => new Date(ms).toLocaleString("tr-TR", {dateStyle:"short",timeStyle:"medium"});
    const statuses = {waiting:"Planlandı", running:"Çalışıyor", completed:"Tamamlandı", failed:"Başarısız",
      expired:"Süresi doldu", cancelled:"İptal edildi", interrupted:"Kesildi · tekrarlanmadı"};
    let book, current, busy = false, generation = 0, pending = false;

    function notice(text = "", problem = false) {
      $("agent-alert").textContent = text;
      $("agent-alert").classList.toggle("problem", problem);
    }

    function reset() {
      generation++;
      busy = pending = false;
      current = book = null;
      $("agent-list").replaceChildren();
      content.replaceChildren();
      history.replaceChildren();
      notice();
    }

    function showCreate() {
      const model = book.local_model;
      content.innerHTML = `
        <h3>Yeni kişisel ajan</h3>
        <p>Bu projede çalışır. Beklerken model veya sanal makine açmaz.</p>
        <form id="agent-create">
          <label>Ad<input id="agent-name" class="input" maxlength="64" required placeholder="Örn. Sürüm takipçisi" autocomplete="off"></label>
          <div class="agent-pair">
            <label>Ömür<select id="agent-life" class="input">
              <option value="0">Kalıcı</option><option value="15">15 dakika</option>
              <option value="60">1 saat</option><option value="480">8 saat</option><option value="1440">24 saat</option>
            </select></label>
            <label>Toplam iş hakkı<input id="agent-runs" class="input" type="number" min="1" max="1000" value="10" required></label>
          </div>
          <fieldset>
            <legend>İzinler</legend>
            <label class="agent-check"><input id="agent-search" type="checkbox" checked> Projede salt okunur arama</label>
            <label class="agent-check"><input id="agent-model" type="checkbox" ${model?"":"disabled"}>
              ${model ? "Yerel model · " + esc(model.model) : "Yerel model bağlı değil"}</label>
            <p>${model ? esc(model.endpoint) + " · Soru, özel not ve seçtiğin aramadan en fazla beş satır paylaşılır."
              : "Model için ayarlarda anahtarsız yerel Chat Completions bağlantısı seç. Giriş ve çıkış fiyatını 0 olarak belirt, API iznini aç ve Fusion’ı kapat."}</p>
            <label id="agent-token-label" hidden>Yanıt başına token sınırı
              <input id="agent-tokens" class="input" type="number" min="1" max="${model?.max_tokens || 1}" value="${Math.min(256,model?.max_tokens || 1)}" disabled required>
            </label>
          </fieldset>
          <p id="agent-limit-note"></p>
          <div><button class="btn btn-primary" id="agent-save">Ajan oluştur</button></div>
        </form>`;
      const toggle = () => {
        const enabled = $("agent-model").checked;
        $("agent-token-label").hidden = !enabled;
        $("agent-tokens").disabled = !enabled;
        $("agent-save").disabled = !enabled && !$("agent-search").checked;
        $("agent-limit-note").textContent = "Başlatılan her iş bir hak kullanır. " +
          ($("agent-life").value === "0" ? "Kayıtlar sen silene kadar şifreli saklanır." : "Süre dolduğunda not, sorgu ve yanıt temizlenir.");
      };
      $("agent-create").onchange = toggle;
      toggle();
      $("agent-create").onsubmit = e => {
        e.preventDefault();
        const enabled = $("agent-model").checked;
        change({kind:"create",name:$("agent-name").value.trim(), lifetime_minutes:Number($("agent-life").value)||null,
          search:$("agent-search").checked,runs:Number($("agent-runs").value),
          model_id:enabled?model.id:null,output_tokens:enabled?Number($("agent-tokens").value):0});
      };
    }

    function showAgent(a) {
      const bound = a.model && book.local_model?.id === a.model.id;
      const reserved = book.jobs.filter(j => j.owner===a.id && j.status==="waiting").length;
      const free = a.remaining - reserved;
      content.innerHTML = `
        <div class="agent-between"><h3>${esc(a.name)}</h3><button class="btn btn-ghost btn-xs" id="agent-remove">Ajanı sil</button></div>
        <p>${a.expires_ms ? date(a.expires_ms)+" tarihine kadar" : "Kalıcı"} · ${free} kullanılabilir iş${reserved ? " · "+reserved+" ayrıldı" : ""}</p>
        <div class="agent-actions mt-10">
          ${a.search ? '<span class="pill pill-emerald">Yerel arama</span>' : ""}
          ${a.model ? '<span class="pill pill-muted">'+esc(a.model.model)+' · '+a.output_tokens+' token</span>' : ""}
        </div>
        ${a.model && !bound ? '<p class="agent-problem">Model veya izin değişti. Önceki ayarları geri yükleyene kadar model çağrısı kapalı.</p>' : ""}
        ${a.model ? `<details><summary>Özel not</summary>
          <form id="agent-note-form"><label>Bu ajanın her sorusunda yerel modele eklenir. Gizli bilgi yazma.
            <textarea class="input" id="agent-note" maxlength="1024">${esc(a.note)}</textarea></label>
            <div><button class="btn btn-secondary btn-sm">Notu kaydet</button></div></form></details>` : ""}
        ${free>0 && (a.search||bound) ? `<form id="agent-run">
          ${bound && a.search ? '<label>İşlem<select id="agent-mode" class="input"><option value="search">Projede ara</option><option value="ask">Yerel modele sor</option></select></label>' : ""}
          ${a.search ? '<label><span id="agent-query-label">Arama terimleri</span><input class="input" id="agent-query" placeholder="Örn. tarih filtresi" maxlength="256"></label>' : ""}
          ${bound ? '<label id="agent-question-label">Soru<textarea class="input" id="agent-question" maxlength="2048" placeholder="Ne öğrenmek istiyorsun?"></textarea></label>' : ""}
          <label id="agent-delay-label">Çalıştırma zamanı<select class="input" id="agent-delay">
            <option value="0">Şimdi</option><option value="60">1 dakika sonra</option><option value="900">15 dakika sonra</option>
            <option value="3600">1 saat sonra</option><option value="86400">Yarın bu saatte</option></select></label>
          <p id="agent-scope"></p>
          <div><button id="agent-go" class="btn btn-primary">Ara</button></div>
        </form>` : '<p class="mt-10">Kullanılabilir iş hakkı ve izinleri kontrol et.</p>'}`;
      $("agent-remove").onclick = () => {
        if (confirm("Ajan, özel notu, bekleyen işleri ve bu ajandaki sonuçlar silinsin mi?")) change({kind:"remove",agent:a.id});
      };
      if (a.model) $("agent-note-form").onsubmit = e => {
        e.preventDefault();
        change({kind:"note",agent:a.id,note:$("agent-note").value});
      };
      if (!$("agent-run")) return;
      const asking = () => !a.search || $("agent-mode")?.value==="ask";
      function toggle() {
        const ask = asking();
        if (a.search) {
          $("agent-query").required=!ask;
          $("agent-query-label").textContent=ask?"Kaynak araması (isteğe bağlı)":"Arama terimleri";
        }
        if (bound) {
          $("agent-question-label").hidden=!ask;
          $("agent-question").required=ask;
        }
        $("agent-delay-label").hidden=ask;
        const later = $("agent-delay").value!=="0";
        $("agent-go").textContent=ask?"Yerel modele sor":later?"Aramayı planla":"Ara";
        $("agent-scope").textContent=ask?"Soru, kayıtlı not ve varsa en fazla beş kaynak satırı yalnız seçili yerel modele gönderilir.":
          later?"Bu proje Studio’da açıkken çalışır. Kapalıysa yeniden açıldığında bir kez çalışır.":"Dosyalar cihazında aranır. Model çağrısı yapılmaz.";
      }
      $("agent-run").onchange = toggle;
      toggle();
      $("agent-run").onsubmit = e => {
        e.preventDefault();
        change({kind:"run",agent:a.id,query:$("agent-query")?.value.trim() || "",
          question:asking()?$("agent-question").value.trim():null,delay_seconds:asking()?0:Number($("agent-delay").value)});
      };
    }

    function renderHistory(a) {
      const jobs = book.jobs.filter(j=>j.owner===a?.id || j.status==="expired").reverse();
      history.innerHTML = jobs.length ? '<h4>'+(a?"İş geçmişi":"Süresi dolan işler")+'</h4>' : "";
      for (const j of jobs) {
        const row = document.createElement("article");
        row.className = "agent-receipt";
        const answer = j.result?.answer;
        const targets = book.agents.filter(t=>t.id!==j.owner && t.search && (!t.expires_ms||t.expires_ms>j.due_ms)
          && t.remaining>book.jobs.filter(w=>w.owner===t.id && w.status==="waiting").length);
        const waiting = j.status==="waiting";
        row.innerHTML = `
          <div class="agent-between">
            <strong>${esc(j.question || j.query || "Geçici ajan")}</strong>
            <small class="${j.status==="completed"?"agent-done":j.error?"agent-problem":""}">${statuses[j.status]}</small>
          </div>
          <p>${date(j.finished_ms || j.due_ms)}${j.from ? " · Devralındı" : ""}
            ${answer?" · "+answer.input_tokens+" giriş ve "+answer.output_tokens+" çıkış tokenı":""}</p>
          ${answer?'<div class="agent-result">'+esc(answer.text)+(answer.truncated?" (Yanıt sınırı)":"")+'</div>':""}
          ${j.error?'<div class="agent-problem">'+esc(j.error)+'</div>':""}
          ${j.result && !j.result.hits.length && j.query?"<p>Eşleşme bulunamadı.</p>":""}
          <div class="agent-actions">
            ${waiting && !j.from && targets.length ? `<select class="input input-sm" aria-label="Hedef ajan">${targets.map(t=>'<option value="'+t.id+'">'+esc(t.name)+'</option>').join("")}</select><button class="btn btn-secondary btn-xs" data-handoff>Devret</button>` : ""}
            ${waiting?'<button class="btn btn-ghost btn-xs" data-cancel>İptal et</button>':""}
            ${j.finished_ms?'<button class="btn btn-ghost btn-xs" data-forget>Kaydı sil</button>':""}
          </div>`;
        const controls=row.querySelector(".agent-actions");
        controls.querySelector("[data-handoff]")?.addEventListener("click",()=>change({kind:"handoff",job:j.id,target:controls.querySelector("select").value}));
        controls.querySelector("[data-cancel]")?.addEventListener("click",()=>change({kind:"cancel",job:j.id}));
        controls.querySelector("[data-forget]")?.addEventListener("click",()=>{
          if (confirm("Bu işin kaydı ve sonucu silinsin mi?")) change({kind:"forget",job:j.id});
        });
        for (const hit of j.result?.hits || []) {
          const button=document.createElement("button");
          button.className="agent-source";
          button.innerHTML='<span>'+esc(hit.path)+' · '+hit.line+'. satır</span><code>'+esc(hit.excerpt)+'</code>';
          button.onclick=async()=>{
            const open=generation;
            try {
              const data=await api("GET","/api/workspace/file?"+new URLSearchParams({path:hit.path,line:hit.line,digest:hit.digest}));
              if(open!==generation || !button.isConnected) return;
              const block=document.createElement("pre");
              block.className="agent-result";
              block.textContent=data.context.lines.map((l,i)=>(data.context.start+i)+"   "+l).join("\n");
              button.replaceWith(block);
            } catch(e) {
              if(open===generation) notice(e.message,true);
            }
          };
          row.insertBefore(button,controls);
        }
        if(j.result?.more) controls.insertAdjacentHTML("beforebegin","<p>İlk beş eşleşme gösteriliyor.</p>");
        history.appendChild(row);
      }
    }

    function render(preserve=false) {
      const list=$("agent-list");
      list.replaceChildren();
      const a=book.agents.find(t=>t.id===current);
      for(const item of book.agents) {
        const b=document.createElement("button");
        b.className="agent-choice";
        b.setAttribute("aria-pressed",String(item===a));
        b.innerHTML='<span class="agent-avatar" aria-hidden="true"><svg width="18" height="18" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.25" stroke-linecap="round"><rect x="2" y="5" width="12" height="9" rx="3"/><path d="M8 5V2M6 8v2m4-2v2"/><circle cx="8" cy="2" r="1"/></svg></span><strong>'+esc(item.name)+"</strong><small>"+(item.expires_ms?"Süreli":"Kalıcı")+" · "+item.remaining+" hak</small>";
        b.onclick=()=>{if(!busy){current=item.id;notice();render();}};
        list.appendChild(b);
      }
      if (!preserve) {
        if(a) showAgent(a); else showCreate();
        content.parentElement.scrollTop=0;
      }
      renderHistory(a);
    }

    async function change(operation=null, automatic=false) {
      if (!panel.open) return;
      if (busy) { if(automatic) pending=true; return; }
      const issued=generation;
      const old=book;
      busy=true;
      if (!automatic) content.inert=history.inert=true;
      if (!automatic) notice(operation?.kind==="run"?"İş yürütülüyor…":"");
      try {
        const next=await api("POST","/api/agents",operation?
          {action:"change",project:old.project,revision:old.revision,operation}:{action:"list"});
        if(issued!==generation) return;
        if(next.workspace!==state.data?.workspace || (old && old.project!==next.project)) {
          panel.close();
          toast("Proje değişti. Ajanları yeniden aç.","error");
          return;
        }
        if(automatic && old && next.revision===old.revision && next.local_model?.id===old.local_model?.id) return;
        book=next;
        if(operation?.kind==="create") current=book.agents.at(-1).id;
        if(operation?.kind==="handoff") current=operation.target;
        if(!old || (current && !book.agents.some(a=>a.id===current))) current=book.agents[0]?.id;
        const preserve=automatic && old && ((!current && $("agent-create")) ||
          (current && old.agents.some(a=>a.id===current) && old.agents.find(a=>a.id===current)?.remaining===book.agents.find(a=>a.id===current)?.remaining))
          && content.contains(document.activeElement);
        notice(operation?.kind==="note"?"Özel not kaydedildi.":"");
        render(preserve);
        if(operation?.kind==="run") {
          const receipt=history.querySelector(".agent-receipt");
          receipt?.scrollIntoView({block:"nearest"});
        }
      } catch(e) {
        if(issued===generation) notice(e.message,true);
      } finally {
        if(issued===generation) {
          busy=content.inert=history.inert=false;
          if(pending) {pending=false;change(null,true);}
        }
      }
    }
    $("agent-close").onclick=()=>panel.close();
    panel.onclose=reset;
    $("agent-add").onclick=()=>{if(!busy && book){current=null;notice();render();$("agent-name").focus();}};
    $("agent-refresh").onclick=()=>change();
    return {
      open() {
        if(!state.data?.workspace){openWorkspaceModal();return;}
        reset();
        $("agent-path").textContent=shortPath(state.data.workspace);
        panel.showModal();
        change();
      },
      refresh:()=>change(null,true),
      close:()=>{if(panel.open){reset();panel.close();}}
    };
  })();

  // ---- Project library. Render only inert text from documents, including HTML imports. ----
  const library = (() => {
    const panel=$("library-panel"), grid=$("library-grid"), list=$("library-list");
    const main=$("library-main"), content=$("library-content"), input=$("library-query");
    const search=$("library-search"), alert=$("library-alert"), esc=escapeHtml;
    let view, busy=false, pending=false, generation=0;
    const dense=$("library-dense"), scope=$("library-scope"), trust=$("library-trust");
    const options=$("library-embedding"), cancel=$("library-cancel");
    function selection() {
      return [...scope.querySelectorAll("input:checked")].map(el=>el.value);
    }
    function updateScope() {
      trust.checked=false;
      options.disabled=options.hidden=!dense.checked;
      $("library-submit").hidden=dense.checked;
      if(!dense.checked)return;
      const ids=new Set(selection());
      let bytes=0,parts=0;
      for(const item of view?.sources||[]) {
        if(ids.has(item.id)){bytes+=item.size;parts+=item.passages;}
      }
      $("library-budget").textContent=ids.size+" belge · "+formatBytes(bytes)+" · "+parts+" parça";
      const model=$("library-model").value.trim(),port=$("library-port").value;
      $("library-grant").textContent="Bu sorguyu ve seçtiğim metinleri 127.0.0.1:"+(port||"…")+
        " adresindeki "+(model||"seçili")+" modeline göndermeyi onaylıyorum.";
      const over=ids.size===0||ids.size>16||parts>512||bytes>131072;
      trust.disabled=over;
      $("library-run-hybrid").disabled=over;
    }
    function resetMode() {
      dense.checked=false;
      updateScope();
      cancel.hidden=true;
      $("library-refresh").hidden=false;
    }
    search.oninput=e=>{if(e.target!==trust)updateScope();};
    $("library-format").onchange=()=>{
      // Only suggest a threshold after the user selects the format.
      $("library-cutoff").value=$("library-format").value==="qwen3"?"0.30":"0.50";
      updateScope();
    };
    dense.onchange=()=>{
      content.replaceChildren();
      notice();
      if(dense.checked && !state.data?.preferences?.api_consent){
        notice("Anlam araması için Ayarlar bölümündeki API Kullanım Onayı gerekli.",true);
      } else if(!dense.checked)home();
    };
    cancel.onclick=async()=>{
      cancel.disabled=true;
      const issued=generation;
      try {
        await api("POST","/api/library/release",{});
      } catch(e) {
        if(panel.open&&issued===generation)notice(e.message,true);
      } finally {cancel.disabled=false;}
    };
    function notice(msg="", problem=false) {
      alert.classList.toggle("problem",problem);
      alert.textContent=msg;
      if(problem)alert.scrollIntoView({block:"nearest"});
    }
    function clear() {
      ++generation;
      view=null;
      grid.inert=busy=pending=false;
      content.replaceChildren();
      list.replaceChildren();
      $("library-count").textContent=$("library-path").textContent="";
      search.reset();
      scope.replaceChildren();
      resetMode();
      search.hidden=false;
      notice();
    }
    function select(id) {
      for(const btn of list.children) btn.setAttribute("aria-pressed",String(btn.dataset.source===id));
      main.scrollTop=0;
    }
    function paint() {
      resetMode();
      list.replaceChildren();
      scope.replaceChildren();
      if(!view.sources.length)scope.textContent="Önce arşive bir kaynak ekle.";
      for(const item of view.sources) {
        const btn=document.createElement("button");
        btn.className="agent-choice";
        btn.dataset.source=item.id;
        btn.title=item.title;
        btn.innerHTML=`<span class="agent-avatar">${item.format==="web"?"WWW":item.format==="html"?"HTM":"TXT"}</span>
          <strong>${esc(item.title)}</strong><small>${esc(item.version || "Yerel kopya")} · ${formatBytes(item.size)}</small>`;
        btn.onclick=()=>read(item,0);
        list.append(btn);
        const label=document.createElement("label"), check=document.createElement("input");
        label.className="agent-check";
        check.type="checkbox";
        check.value=item.id;
        label.append(check,document.createTextNode(item.title+" · "+(item.version||"Yerel kopya")+" · "+formatBytes(item.size)));
        scope.append(label);
      }
      $("library-count").textContent=`${view.sources.length} / ${view.max_sources} kaynak · ${formatBytes(view.bytes)} / ${formatBytes(view.max_bytes)}`;
    }
    function home() {
      select(null);
      search.hidden=false;
      const ready=view.sources.length>0;
      content.innerHTML=`<section class="library-welcome">
        <div class="library-label">${ready?"ÇEVRİMDIŞI ARAMA":"PROJEYE ÖZEL"}</div>
        <h3>${ready?"Kaynağına kadar izle":"İlk kaynağını ekle"}</h3>
        <p>${ready?"Türkçe veya İngilizce ara. Bir sonucu seçtiğinde kaydedilen sürümü ve alıntının geçtiği satırı görebilirsin.":
          "Bir dosya seç, bir metin yapıştır veya izin vererek bir belge indir. Her proje kendi arşivini kullanır."}</p>
        <p>Varsayılan arama bu cihazda, model ve internet kullanmadan çalışır.</p>
        <button id="library-start" class="btn btn-secondary">${ready?"Bir kaynak daha ekle":"Kaynak ekle"}</button>
        </section>`;
      $("library-start").onclick=()=>edit();
    }
    function edit(web=false, previous=null) {
      notice();
      select(previous?.id);
      resetMode();
      search.hidden=true;
      content.innerHTML=`<div class="agent-between"><h3>${previous?"Kaynağı güncelle":"Kaynak ekle"}</h3>
          <button class="btn btn-ghost btn-xs" id="library-back">Vazgeç</button></div>
        ${previous?"":`<div class="library-modes">
          <button class="btn btn-ghost" id="library-local" aria-pressed="${!web}">Dosya veya metin</button>
          <button class="btn btn-ghost" id="library-web" aria-pressed="${web}">Web belgesi</button></div>`}
        <form id="library-form" autocomplete="off">
          <div class="agent-pair">
            <label>Kaynak adı<input id="library-name" class="input" maxlength="180" required placeholder="Kurulum kılavuzu"></label>
            <label>Sürüm (isteğe bağlı)<input id="library-version" class="input" maxlength="64" placeholder="v1.0"></label>
          </div>
          ${web?`<label>Belge adresi<input id="library-url" type="url" class="input" required maxlength="768"
            placeholder="https://doc.rust-lang.org/book/ch01-01-installation.html" ${previous?"readonly":""}></label>
            <p>Rust ve Python 3 belgelerinin HTML sayfaları ile RFC Editor metinleri desteklenir. Yönlendirmeler izlenmez.</p>
            <fieldset><legend>Tek seferlik ağ izni</legend>
            <p>Site IP adresini ve istenen adresi görebilir. Bu işlem sitenin robots.txt dosyasını ve seçtiğin belgeyi ister. Arama geçmişin ve proje içeriğin gönderilmez.</p>
            <label class="agent-check"><input type="checkbox" id="library-allow" required>Bu sayfayı arşivleme hakkım var ve bu isteğe izin veriyorum.</label></fieldset>`:
          `<label>Dosya seç · UTF-8, en fazla 512 KiB<input id="library-file" type="file" accept=".txt,.md,.rst,.html,.htm"></label>
            <label>Belge metni<textarea class="input" id="library-body" required rows="6" placeholder="Dosya seç veya metni buraya yapıştır."></textarea></label>
            <label class="agent-check"><input type="checkbox" id="library-html">HTML içindeki metni ayıkla</label>`}
          <div class="agent-actions"><button class="btn btn-primary" id="library-save" ${web?"disabled":""}>
          ${web?"İzin ver ve getir":previous?"Kopyayı değiştir":"Arşive ekle"}</button></div>
        </form>`;
      const name=$("library-name"), version=$("library-version"), form=$("library-form");
      name.value=previous?.title||"";
      version.value=previous?.version||"";
      $("library-back").onclick=()=>{notice();home();input.focus();};
      if(!previous) {
        $("library-local").onclick=()=>{if(web)edit();};
        $("library-web").onclick=()=>{if(!web)edit(true);};
      }
      if(web) {
        const allow=$("library-allow"), url=$("library-url"), save=$("library-save");
        url.value=previous?.url||"";
        allow.onchange=()=>{save.disabled=!allow.checked;};
        url.oninput=()=>{allow.checked=false;save.disabled=true;};
      } else {
        const file=$("library-file"), body=$("library-body");
        file.onchange=async()=>{
          const chosen=file.files[0];
          if(!chosen)return;
          body.value="";
          notice();
          try {
            if(chosen.size>524288)throw Error("En fazla 512 KiB büyüklüğünde bir dosya seç.");
            const text=new TextDecoder("utf-8",{fatal:true}).decode(await chosen.arrayBuffer());
            if(!form.isConnected || file.files[0]!==chosen)return;
            if(!previous)name.value=chosen.name;
            body.value=text;
            $("library-html").checked=/\.html?$/i.test(chosen.name);
          } catch(e) {
            if(form.isConnected && file.files[0]===chosen) {
              file.value="";
              notice(e instanceof TypeError?"Dosya geçerli bir UTF-8 metni olmalı.":e.message,true);
            }
          }
        };
      }
      form.onsubmit=e=>{
        e.preventDefault();
        const data={title:name.value.trim(),version:version.value.trim(),replace:previous?.id};
        if(web) {
          if(!$("library-allow").checked)return;
          $("library-allow").checked=false;
          $("library-save").disabled=true;
          run({kind:"fetch",...data,url:$("library-url").value.trim(),allow_once:true});
        } else run({kind:"import",...data,html:$("library-html").checked,text:$("library-body").value});
      };
      if(!previous)name.focus();
    }
    function read(source,offset) {
      run({kind:"open",id:source.id,digest:source.digest,offset});
    }
    function renderSourcePage({source:s,text,line,next,offset}) {
      resetMode();
      search.hidden=false;
      select(s.id);
      content.innerHTML=`<h3>${esc(s.title)}</h3>
        <p>${esc(s.version||"Sürüm belirtilmedi")} · Satır ${line} · ${formatBytes(s.size)} ·
          ${esc(new Date(s.observed_ms).toLocaleString("tr-TR"))}</p>
        ${s.url?`<p>${esc(s.url)}</p>`:""}
        <pre></pre>
        <div class="agent-actions">
          ${offset?'<button class="btn btn-secondary btn-xs" id="library-first">Başa dön</button>':""}
          ${next?'<button class="btn btn-secondary btn-xs" id="library-next">Devamını oku</button>':""}
          <button class="btn btn-ghost btn-xs" id="library-change">${s.format==="web"?"Web kopyasını güncelle":"Kopyayı değiştir"}</button>
          <button class="btn btn-ghost btn-xs" id="library-remove">Arşivden sil</button>
        </div>
        <details><summary>Kopyanın içerik özeti</summary><code>${esc(s.digest)}</code></details>`;
      content.querySelector("pre").textContent=text;
      if(offset)$("library-first").onclick=()=>read(s,0);
      if(next)$("library-next").onclick=()=>read(s,next);
      $("library-change").onclick=()=>edit(s.format==="web",s);
      $("library-remove").onclick=()=>{
        if(confirm("“"+s.title+"” bu projenin arşivinden silinsin mi?"))run({kind:"remove",id:s.id});
      };
    }
    function ask(hit,back) {
      const model=view.answer_model;
      if(!model)return;
      notice();
      search.hidden=true;
      select(hit.id);
      content.innerHTML=`<div class="agent-between"><h3>Alıntıya sor</h3>
        <button id="library-return" class="btn btn-ghost btn-sm">Sonuçlara dön</button></div>
        <p>${esc(hit.title)}${hit.version?" · "+esc(hit.version):""} · Satır ${hit.line}</p>
        <pre dir="auto"></pre>
        <form id="library-question-form" autocomplete="off">
          <label>Sorun<input required class="input" id="library-question" maxlength="320"></label>
          <fieldset>
            <legend>Tek seferlik izin</legend>
            <strong>${esc(model.model)} · 127.0.0.1:${model.port}</strong>
            <p>Model, yukarıdaki metinden kısa bir alıntı seçer. En fazla ${model.max_tokens} çıktı tokenı kullanır. Yalnız güvendiğin bir yerel sunucuya izin ver.</p>
            <label class="agent-check"><input id="library-answer-grant" type="checkbox" required>Bu soruyu ve gösterilen alıntıyı bu modele göndermeyi onaylıyorum.</label>
          </fieldset>
          <div class="agent-actions"><button id="library-answer-submit" class="btn btn-primary" disabled>Yerel modele sor</button></div>
        </form>`;
      content.querySelector("pre").textContent=hit.excerpt;
      const question=$("library-question"), grant=$("library-answer-grant"), submit=$("library-answer-submit");
      question.value=input.value.trim();
      question.oninput=()=>{grant.checked=false;submit.disabled=true;};
      grant.onchange=()=>{submit.disabled=!grant.checked||!question.value.trim();};
      $("library-return").onclick=()=>{search.hidden=false;back();};
      $("library-question-form").onsubmit=e=>{
        e.preventDefault();
        if(!grant.checked||!question.value.trim()||busy)return;
        grant.checked=false;
        submit.disabled=true;
        const {id,digest,offset,line,excerpt}=hit;
        run({kind:"answer",request:{model_id:model.id,id,digest,offset,line,excerpt,
          question:question.value.trim(),allow_once:true}});
      };
      question.focus({preventScroll:true});
    }
    function renderAnswer(data,question) {
      const {answer,citation:c}=data;
      const source=view.sources.find(s=>s.id===c.id && s.digest===c.digest);
      if(!source)throw Error("Kaynak değişti. Yeniden ara.");
      view.revision=data.revision;
      select(c.id);
      notice();
      search.hidden=false;
      content.innerHTML=`<section class="library-answer" aria-live="polite">
        <div class="library-label">YEREL MODEL · ${esc(data.model)}</div>
        <h3 dir="auto">${esc(question)}</h3>
        ${answer?`<blockquote dir="auto" id="library-answer-text">${esc(answer.text)}</blockquote>`:
          '<p id="library-no-answer">Model bu metinden doğrulanabilen bir yanıt seçemedi. Başka bir alıntı deneyebilirsin.</p>'}
        <p>${data.input_tokens} girdi · ${data.output_tokens} çıktı tokenı</p></section>
        <button id="library-citation" class="agent-source">
          <strong>${esc(source.title)}${source.version?" · "+esc(source.version):""} · Satır ${c.line}</strong>
          <code dir="auto"></code><span>Kaynağı aç →</span>
        </button>
        <p>Alıntının kaynakta geçtiği kontrol edilir. Soruna uygunluğunu bağlamıyla birlikte değerlendir.</p>`;
      const code=$("library-citation").querySelector("code");
      if(answer) {
        const bytes=new TextEncoder().encode(c.excerpt), n=answer.offset-c.offset;
        const start=new TextDecoder("utf-8",{fatal:true,ignoreBOM:true}).decode(bytes.subarray(0,n)).length;
        const mark=document.createElement("mark");
        mark.textContent=answer.text;
        code.append(c.excerpt.slice(0,start),mark,c.excerpt.slice(start+answer.text.length));
      } else code.textContent=c.excerpt;
      $("library-citation").onclick=()=>read(source,c.offset);
    }
    function results(data,files) {
      select(null);
      content.innerHTML=`<div class="agent-between"><h3>Arşivde ${data.hits.length} sonuç</h3>
        <span class="muted-xs">${data.passages.toLocaleString("tr-TR")} parça</span></div>`;
      if(data.embedding){
        const e=data.embedding, summary=document.createElement("p");
        summary.className="library-summary";
        summary.textContent=e.model+" · "+e.sources+" belge · "+e.input_tokens+" girdi tokenı · "+
          (e.cached?"Bellekteki dizin kullanıldı":"Vektörler hazırlandı")+" · "+formatBytes(e.vector_bytes);
        content.append(summary);
      }
      if(!data.hits.length)content.insertAdjacentHTML("beforeend",data.embedding?
        "<p>Seçilen belgelerde terim eşleşmesi veya eşiği geçen bir alıntı bulunamadı.</p>":
        "<p>Arşivde eşleşme bulunamadı.</p>");
      for(const hit of data.hits) {
        const card=document.createElement("button");
        card.className="agent-source library-hit";
        let match=hit.direct?"Terim eşleşmesi":"Sözlük eşleşmesi";
        if(hit.similarity_milli!=null) {
          match=(hit.lexical?"Karma eşleşme":"Anlam eşleşmesi")+" · Benzerlik "+(hit.similarity_milli/1000).toFixed(3);
        }
        card.innerHTML=`<strong>${esc(hit.title)}${hit.version?" · "+esc(hit.version):""}</strong>
          <code>${esc(hit.excerpt)}</code>
          <span>Satır ${hit.line} · ${esc(match)} · ${hit.url?esc(hit.url):"Yerel kopya"}</span>`;
        card.onclick=()=>read(hit,hit.offset);
        if(view.answer_model) {
          const group=document.createElement("div"), button=document.createElement("button");
          group.className="library-result";
          button.className="btn btn-secondary btn-sm library-ask";
          button.textContent="Alıntıya sor";
          button.onclick=()=>ask(hit,()=>results(data,files));
          group.append(card,button);
          content.append(group);
        } else content.append(card);
      }
      if(data.hits.length && !view.answer_model)content.insertAdjacentHTML("beforeend",
        "<p>Alıntıya soru sormak için Ayarlar bölümünden ücretsiz, anahtarsız bir yerel sohbet modeli seç ve API kullanımını onayla.</p>");
      if(!files)return;
      content.insertAdjacentHTML("beforeend",`<h3>Projede ${files.hits.length}${files.truncated?"+":""} sonuç</h3>`);
      for(const hit of files.hits) {
        const card=document.createElement("button");
        card.className="agent-source library-file-hit";
        card.innerHTML=`<strong>${esc(hit.path)} · ${hit.path_only?"Dosya adı":"Satır "+hit.line}</strong>
          <code>${esc(hit.excerpt)}</code>`;
        card.onclick=()=>run({kind:"code",hit});
        content.append(card);
      }
    }
    function codePage(data) {
      select(null);
      content.innerHTML=`<h3>${esc(data.path)}</h3><p>Proje dosyası · ${esc(data.digest)}</p><pre></pre>`;
      const ctx=data.context;
      content.querySelector("pre").textContent=ctx?ctx.lines.map((s,i)=>`${ctx.start+i}   ${s}`).join("\n"):"Önizleme yok.";
    }
    async function run(operation=null, automatic=false) {
      if(!panel.open)return;
      if(busy){if(automatic)pending=true;return;}
      const issued=generation, old=view, kind=operation?.kind;
      const active=()=>panel.open && issued===generation;
      busy=true;
      if(!automatic){
        grid.inert=true;
        const inference=kind==="hybrid"||kind==="answer";
        cancel.hidden=!inference;
        $("library-refresh").hidden=inference;
        if(inference){
          content.replaceChildren();
          notice(kind==="answer"?"Yerel model alıntıyı okuyor…":"Seçtiğin yerel model belgeleri karşılaştırıyor…");
          alert.scrollIntoView({block:"nearest"});
        } else notice(kind==="fetch"?"Web belgesi alınıyor…":kind==="search"?"Yerel dizin aranıyor…":"");
      }
      try {
        if(kind==="code") {
          const {path,line,digest}=operation.hit;
          const q=new URLSearchParams({path,line,digest,workspace:old.workspace});
          const file=await api("GET","/api/workspace/file?"+q);
          if(active())codePage(file);
          return;
        }
        const data=await api("POST","/api/library",operation?
          {action:"use",project:old.project,revision:old.revision,operation}:{action:"list"});
        if(!active())return;
        if(data.workspace!==state.data?.workspace || (old && data.project && old.project!==data.project)){
          panel.close();
          toast("Proje değişti. Arşivi yeniden aç.","error");
          return;
        }
        if(kind==="search"||kind==="hybrid") {
          let files=null;
          if($("library-code").checked) {
            try {
              files=await api("POST","/api/workspace/search",{query:operation.query,workspace:old.workspace,transient:true});
            } catch(e) {
              if(active())notice("Proje araması tamamlanamadı. "+e.message,true);
            }
          }
          if(active()) {
            if(!alert.classList.contains("problem"))notice();
            if(kind==="hybrid")resetMode();
            results(data,files);
          }
        } else if(kind==="answer") {
          renderAnswer(data,operation.request.question);
        } else if(kind==="open") {
          renderSourcePage(data);
        } else {
          if(automatic && data.revision===old?.revision)return;
          view=data;
          paint();
          if(automatic && $("library-form")){
            if($("library-allow")) {
              $("library-allow").checked=false;
              $("library-save").disabled=true;
            }
            if(!alert.classList.contains("problem"))notice("Arşiv değişti. Kaydetmeden önce bilgileri kontrol et.");
            return;
          }
          home();
          if(data.cleanup_pending)notice("Değişiklik kaydedildi. Eski kopyanın temizlenmesi bekliyor.",true);
          else if(kind)notice(kind==="remove"?"Kaynak silindi.":"Kaynak arşive kaydedildi.");
          else if(automatic && !alert.classList.contains("problem"))notice("Arşiv değişti. Yeniden ara.");
        }
      } catch(e) {
        if(active()){
          if(kind==="open" || kind==="code" || kind==="search" || kind==="hybrid")content.replaceChildren();
          if(kind==="answer"){
            search.hidden=false;
            home();
          }
          notice(e.message,true);
          if(!automatic && (kind==="fetch" || kind==="answer" || e.status===409))pending=true;
        }
      } finally {
        if(issued===generation) {
          busy=grid.inert=false;
          cancel.hidden=true;
          $("library-refresh").hidden=false;
          if(!automatic && !search.hidden && panel.open)input.focus({preventScroll:true});
          if(pending){pending=false;run(null,true);}
        }
      }
    }
    search.onsubmit=e=>{
      e.preventDefault();
      const query=input.value.trim();
      if(!view||busy||!query)return;
      if(!dense.checked)return run({kind:"search",query});
      if(!trust.checked||trust.disabled)return;
      trust.checked=false;
      run({kind:"hybrid",query,embedding:{
        sources:selection(),model:$("library-model").value.trim(),port:Number($("library-port").value),
        format:$("library-format").value,allow_local:true,
        min_similarity_milli:Math.round(Number($("library-cutoff").value)*1000)
      }});
    };
    $("library-add").onclick=()=>{if(view && !busy)edit();};
    $("library-close").onclick=()=>panel.close();
    panel.onkeydown=e=>{
      if(e.key==="Escape"){
        e.preventDefault();
        panel.close();
      }
    };
    $("library-refresh").onclick=()=>run();
    panel.onclose=()=>{
      clear();
      api("POST","/api/library/release",{}).catch(()=>{});
    };
    return {
      open(){
        if(!state.data?.workspace){openWorkspaceModal();return;}
        clear();
        $("library-path").textContent=shortPath(state.data.workspace);
        panel.showModal();
        run();
      },
      refresh:()=>run(null,true),
      close:()=>{if(panel.open)panel.close();}
    };
  })();


  // ---- Modals ----
  function openModal(id) { $(id).classList.remove("hidden"); }
  function closeModal(id) { $(id).classList.add("hidden"); }
  function closeAllModals() {
    document.querySelectorAll(".modal-backdrop").forEach((m) => m.classList.add("hidden"));
  }

  function openSettingsModal() {
    const d = state.data;
    if (!d) return;
    $("pref-api-consent").checked = Boolean(d.preferences && d.preferences.api_consent);
    $("pref-spending").value =
      d.preferences && d.preferences.spending_micro_usd != null
        ? (d.preferences.spending_micro_usd / 1_000_000).toString()
        : "";
    renderProvidersList();
    renderPresetsGrid();
    openModal("modal-settings");
  }

  function renderFusion() {
    const active = state.data?.settings;
    const panel = $("fusion-settings");
    panel.hidden = !active;
    if (!active) return;
    const label = p => p.provider_id + " / " + p.model;
    const storedApi = p => p.endpoint.startsWith("https://") && p.credential.mode === "stored";
    const options = state.data.providers.filter(p => !p.active && p.config_id);
    const select = $("fusion-worker");
    const allow = $("fusion-allow");
    const preview = $("fusion-preview");
    const apply = $("fusion-apply");
    const worker = active.fusion_worker;
    state.fusionPlanner = active.config_id;
    $("fusion-status").textContent = worker ? "Etkin" : "Normal";
    $("fusion-description").textContent = "Sohbet, plan ve inceleme · " + label(active)
      + (worker ? " · Uygulama · " + label(worker) : " · Ek modele otomatik geçiş kapalı.");
    select.replaceChildren(new Option("Normal · Tek model", ""));
    for (const p of options) {
      const option = new Option(label(p), p.config_id);
      option.selected = !!worker && worker.provider_id === p.provider_id && worker.model === p.model && worker.endpoint === p.endpoint;
      select.add(option);
    }
    allow.replaceChildren();
    const apiModels = [active, ...options.filter(storedApi)];
    $("fusion-recommendation").hidden = !storedApi(active) || apiModels.length < 2;
    for (const p of apiModels) {
      const row = document.createElement("label");
      const box = document.createElement("input");
      box.type = "checkbox";
      box.value = p.config_id;
      row.append(box, label(p));
      allow.append(row);
    }
    function describe() {
      const picked = options.find(p => p.config_id === select.value);
      preview.textContent = picked
        ? "Onayla ve sabitle · " + label(active) + " + " + label(picked)
        : worker ? "Fusion kapatılacak." : "Tek model seçili. İkinci bir model ekleyerek Fusion kullanabilirsin.";
      apply.disabled = !picked && !worker;
    }
    select.onchange = describe;
    describe();
    $("fusion-suggest").onclick = () => {
      const ids = new Set([...allow.querySelectorAll("input:checked")].map(el => el.value));
      const candidates = options.filter(p => storedApi(p) && ids.has(p.config_id));
      if (!ids.has(active.config_id) || !candidates.length) {
        preview.textContent = "Planlayana ve en az bir uygulayıcıya izin ver.";
        return;
      }
      const price = p => p.rate_card.source === "Unknown" ? Infinity
        : p.rate_card.input_micro_usd_per_1m + p.rate_card.output_micro_usd_per_1m;
      candidates.sort((a, b) => price(a) - price(b));
      select.value = candidates[0].config_id;
      describe();
      preview.textContent = (price(candidates[0]) === Infinity
        ? "Fiyatlar bilinmiyor. İlk izinli seçenek · "
        : "Eşit girdi ve çıktı miktarı için en düşük kayıtlı fiyat · ") + label(candidates[0]);
    };
    // An old suggestion must not survive removal of its permission.
    allow.onchange = () => { select.value = ""; describe(); };
    apply.onclick = async () => {
      if (!confirm(preview.textContent + "\nSeçim yeni görevler için geçerli olacak. Onaylıyor musun?")) return;
      apply.disabled = true;
      try {
        await api("POST", "/api/settings/fusion", {
          planner: state.fusionPlanner,
          worker: select.value || null,
          confirmed: true
        });
        await refreshBootstrap();
        renderProvidersList();
        toast("Model seçimi kaydedildi.", "success");
      } catch (e) {
        toast(e.message, "error");
        await refreshBootstrap();
        renderProvidersList();
      }
    };
  }

  function renderProvidersList() {
    renderFusion();
    const el = $("providers-list");
    const providers = (state.data && state.data.providers) || [];
    if (!providers.length) {
      el.innerHTML = '<div class="muted-xs">Henüz kayıtlı sağlayıcı yok. Aşağıdan ekle.</div>';
      return;
    }
    el.innerHTML = providers
      .map(
        (p) =>
          '<div data-config="' + escapeHtml(p.config_id) + '" class="provider-row ' + (p.active ? "active" : "") + '">' +
          '<div><div class="conv-title">' + escapeHtml(p.provider_id) + " / " + escapeHtml(p.model) + (p.active ? ' <span class="pill pill-emerald">Aktif</span>' : "") + "</div>" +
          '<div class="muted-xs">' + escapeHtml(p.endpoint) + " · " + p.context_tokens.toLocaleString("tr-TR") + " ctx</div></div>" +
          '<div class="provider-actions">' +
          (!p.active ? '<button class="btn btn-primary btn-xs prov-select-btn" data-idx="' + p.index + '">Seç</button>' : "") +
          '<button class="btn btn-secondary btn-xs prov-models-btn" data-idx="' + p.index + '">Modeller</button>' +
          '<button class="btn btn-ghost btn-xs prov-edit-btn" data-idx="' + p.index + '">Düzenle</button>' +
          '<button class="btn btn-ghost btn-xs prov-del-btn" data-idx="' + p.index + '">Sil</button>' +
          "</div></div>"
      )
      .join("");
  }

  function renderPresetsGrid() {
    const grid = $("presets-grid");
    const presets = (state.data && state.data.presets) || [];
    grid.innerHTML =
      presets
        .map(
          (p, i) =>
            '<button type="button" class="preset-chip" data-preset="' + i + '">' + escapeHtml(p.label) + "</button>"
        )
        .join("") +
      '<button type="button" class="preset-chip" data-preset="custom">Özel (Custom)</button>';
  }

  function updateCredInputUI() {
    const mode = $("f-cred-mode").value;
    const wrap = $("cred-value-wrap");
    const label = $("cred-value-label");
    const input = $("f-cred-value");
    if (mode === "none" || mode === "keep") {
      wrap.classList.add("hidden");
    } else {
      wrap.classList.remove("hidden");
      if (mode === "stored") {
        label.textContent = "API Anahtarı (Şifreli saklanır, geri okunmaz)";
        input.type = "password";
        input.placeholder = "sk-...";
      } else if (mode === "env") {
        label.textContent = "Ortam Değişkeni Adı";
        input.type = "text";
        input.placeholder = "OPENAI_API_KEY";
      } else {
        label.textContent = "Yerel Anahtar Dosya Yolu";
        input.type = "text";
        input.placeholder = "/path/to/key.txt";
      }
    }
  }

  function resetProviderForm() {
    state.editProviderIndex = null;
    state.editProviderConfig = null;
    $("provider-form-title").textContent = "Yeni Sağlayıcı Ekle";
    $("btn-reset-provider-form").classList.add("hidden");
    $("opt-cred-keep").disabled = true;
    $("f-provider-id").value = "";
    $("f-protocol").value = "openai_chat_completions";
    $("f-base-url").value = "";
    $("f-cred-mode").value = "stored";
    $("f-cred-value").value = "";
    $("f-model").value = "";
    $("f-context").value = "128000";
    $("f-output").value = "8192";
    $("f-in-price").value = "";
    $("f-out-price").value = "";
    $("f-json-obj").checked = true;
    $("f-json-schema").checked = false;
    $("f-vision").checked = false;
    updateCredInputUI();
  }

  async function openWorkspaceModal() {
    $("f-workspace-path").value = (state.data && state.data.workspace) || "";
    openModal("modal-workspace");
    const box = $("workspace-doctor-box");
    box.innerHTML = '<div class="muted-xs">Ortam kontrol ediliyor...</div>';
    try {
      const doc = await api("GET", "/api/workspace/doctor");
      box.innerHTML =
        '<div class="card-title mb-8">Ortam &amp; Proje Doctor</div><pre class="status-pre">' +
        escapeHtml(JSON.stringify(doc, null, 2)) + "</pre>";
    } catch (e) {
      box.innerHTML = '<div class="msg-notice error">' + escapeHtml(e.message) + "</div>";
    }
  }

  // ---- Command Palette ----
  function openPalette() {
    openModal("modal-palette");
    const input = $("palette-input");
    input.value = "";
    renderPalette("");
    input.focus();
  }

  function renderPalette(query) {
    const d = state.data;
    const cmds = (d && d.commands) || [];
    const q = query.trim().toLowerCase();
    const filtered = cmds.filter(
      (c) => !q || c.name.toLowerCase().includes(q) || c.description.toLowerCase().includes(q)
    );
    $("palette-list").innerHTML = filtered
      .map(
        (c, i) =>
          '<div class="ac-item' + (i === 0 ? " active" : "") + '" data-cmd="' + escapeHtml(c.name) + '">' +
          '<span class="ac-cmd">' + escapeHtml(c.name) + '</span><span class="ac-desc">' + escapeHtml(c.description) + "</span></div>"
      )
      .join("");
  }

  // ---- Search ----
  function openSearchBar() {
    $("search-bar").classList.remove("hidden");
    $("search-input").focus();
  }

  function applySearchHighlight() {
    const q = state.searchQuery.trim().toLowerCase();
    const bubbles = document.querySelectorAll("#messages-list .msg-bubble");
    state.searchHits = [];
    bubbles.forEach((b) => {
      if (q && b.textContent.toLowerCase().includes(q)) {
        state.searchHits.push(b);
      }
    });
    state.searchIndex = state.searchHits.length ? 0 : -1;
    updateSearchUI();
  }

  function updateSearchUI() {
    $("search-count").textContent = state.searchHits.length
      ? state.searchIndex + 1 + "/" + state.searchHits.length
      : "0/0";
    if (state.searchIndex >= 0 && state.searchHits[state.searchIndex]) {
      state.searchHits[state.searchIndex].scrollIntoView({ behavior: "smooth", block: "center" });
    }
  }

  function copyTranscript() {
    const conv = state.data && state.data.active_conversation;
    if (!conv) return;
    const lines = (conv.messages || []).map((m) => {
      if (m.role === "user") return "SEN:\n" + m.text;
      if (m.role === "assistant") return "MELISSA:\n" + (m.text || "");
      return "TOOL (" + m.call_id + "):\n" + m.content;
    });
    navigator.clipboard.writeText(lines.join("\n\n---\n\n")).then(
      () => toast("Transkript panoya kopyalandı.", "success"),
      () => toast("Panoya kopyalanamadı.", "error")
    );
  }

  const narrow = window.matchMedia("(max-width: 820px)");
  function showPanel(panel, show) {
    $(panel).classList.toggle("collapsed", !show);
    $("btn-toggle-" + panel).setAttribute("aria-expanded", String(show));
    if (panel === "inspector") $("btn-toggle-inspector").classList.toggle("active", show);
    if (narrow.matches && show) showPanel(panel === "sidebar" ? "inspector" : "sidebar", false);
  }

  function switchTab(tab) {
    state.activeTab = tab;
    showPanel("inspector", true);
    document.querySelectorAll(".tab-btn").forEach((b) => b.classList.toggle("active", b.dataset.tab === tab));
    document.querySelectorAll(".inspector-panel").forEach((p) => p.classList.toggle("active", p.id === "tab-" + tab));
    if (tab === "diff") loadDiffTab();
    if (tab === "files") loadFilesTab();
    if (tab === "status") renderStatusTab();
    if (tab === "tasks") renderTasksTab();
  }

  // ---- SSE Live Stream ----
  function connectSSE() {
    if (state.sse) state.sse.close();
    const es = new EventSource("/api/events?token=" + encodeURIComponent(TOKEN));
    state.sse = es;

    es.addEventListener("ready", () => {
      $("sse-dot").className = "status-dot connected";
      $("sse-label").textContent = "Yerel sunucu bağlı";
      const reconnect = state.disconnected;
      state.disconnected = false;
      if (reconnect || !state.started) startView();
    });

    es.addEventListener("delta", (e) => {
      try {
        const { text } = JSON.parse(e.data);
        if (state.data && state.data.active_job) {
          state.data.active_job.live_text = (state.data.active_job.live_text || "") + text;
          const bubble = $("live-stream-bubble");
          if (bubble) {
            bubble.innerHTML = renderMarkdown(state.data.active_job.live_text) + '<span class="live-cursor"></span>';
            const scroll = $("messages-scroll");
            scroll.scrollTop = scroll.scrollHeight;
            return;
          }
        }
        refreshBootstrap(true);
      } catch {}
    });

    es.addEventListener("agent_delta", (e) => {
      try {
        const { text } = JSON.parse(e.data);
        if (state.data && state.data.active_job) {
          state.data.active_job.live_text = (state.data.active_job.live_text || "") + text;
          const bubble = $("live-stream-bubble");
          if (bubble) {
            bubble.innerHTML = renderMarkdown(state.data.active_job.live_text) + '<span class="live-cursor"></span>';
            const scroll = $("messages-scroll");
            scroll.scrollTop = scroll.scrollHeight;
          }
        }
      } catch {}
    });

    es.addEventListener("tool", () => refreshBootstrap(true));
    es.addEventListener("message", () => refreshBootstrap(true));
    es.addEventListener("agents_changed", agents.refresh);
    es.addEventListener("library_changed",library.refresh);
    es.addEventListener("state_changed", () => {
      refreshBootstrap(true);
      if (state.activeTab === "diff" && !state.committingStage) loadDiffTab();
    });

    es.onerror = () => {
      state.disconnected = true;
      $("connection-warning").classList.remove("hidden");
      $("sse-dot").className = "status-dot error";
      $("sse-label").textContent = "Yeniden bağlanıyor...";
    };
  }

  // ---- Event Wiring ----
  function bindEvents() {
    const resetPanels = () => {
      showPanel("sidebar", !narrow.matches);
      showPanel("inspector", !narrow.matches);
    };
    resetPanels();
    narrow.addEventListener("change", resetPanels);
    for (const panel of ["sidebar", "inspector"]) {
      $("btn-toggle-" + panel).onclick = () => showPanel(panel, $(panel).classList.contains("collapsed"));
    }
    document.querySelectorAll(".studio-nav button").forEach(btn => {
      btn.onclick = () => switchTab(btn.dataset.view);
    });
    $("btn-agents").onclick = agents.open;
    $("btn-library").onclick = library.open;
    $("btn-workspace").onclick = () => openWorkspaceModal();
    $("btn-model-pill").onclick = () => openSettingsModal();
    $("btn-settings").onclick = () => openSettingsModal();
    $("btn-context-pill").onclick = () => switchTab("status");
    $("btn-palette").onclick = () => openPalette();
    $("btn-search").onclick = () => openSearchBar();
    $("btn-toggle-tools").onclick = () => {
      state.toolsExpanded = !state.toolsExpanded;
      $("btn-toggle-tools").classList.toggle("active", state.toolsExpanded);
      renderMessages();
    };
    $("btn-exit").onclick = () => shutdownApp();
    $("btn-new-chat").onclick = () => createNewConversation();
    $("thread-filter").oninput = () => renderSidebar();

    $("btn-mode-chat").onclick = () => setPlanMode(false);
    $("btn-mode-plan").onclick = () => setPlanMode(true);
    $("btn-compact").onclick = () => sendMessage("/compact");
    $("btn-send").onclick = () => sendMessage();
    $("btn-stop").onclick = async () => {
      try {
        await api("POST", "/api/chat/stop", {});
      } catch (e) {
        toast(e.message, "error");
      }
    };
    $("btn-queue-msg").onclick = () => sendMessage(null, true);
    $("btn-apply-proposal").onclick = () => openApplyModal();
    $("btn-confirm-approval").onclick = async () => {
      const c = state.pendingApproval;
      if (!c || $("btn-confirm-approval").disabled) return;
      $("btn-confirm-approval").disabled = true;
      try {
        await api("POST", "/api/execution/approve", {
          conversation_id: c.conversation_id,
          task_id: c.task_id,
          request_id: c.approval.request_id,
          digest: c.approval.digest,
        });
        closeModal("modal-approval");
        toast("Görev onaylandı ve başlatıldı.", "success");
      } catch (e) {
        toast(e.message, "error");
      } finally {
        state.pendingApproval = null;
        closeModal("modal-approval");
        $("btn-confirm-approval").disabled = false;
      }
    };

    // Composer keyboard & autocomplete
    const composer = $("composer-input");
    composer.oninput = () => {
      autoResizeComposer();
      saveDraft(composer.value);
      updateAutocomplete(composer.value);
    };
    composer.onkeydown = (e) => {
      if (e.isComposing) return;
      if (state.acItems.length && !$("autocomplete-popover").classList.contains("hidden")) {
        if (e.key === "ArrowDown") {
          e.preventDefault();
          state.acIndex = (state.acIndex + 1) % state.acItems.length;
          renderAutocomplete();
          return;
        }
        if (e.key === "ArrowUp") {
          e.preventDefault();
          state.acIndex = (state.acIndex - 1 + state.acItems.length) % state.acItems.length;
          renderAutocomplete();
          return;
        }
        if (e.key === "Tab" || (e.key === "Enter" && !e.shiftKey)) {
          e.preventDefault();
          applyAutocomplete(state.acItems[state.acIndex]);
          return;
        }
        if (e.key === "Escape") {
          $("autocomplete-popover").classList.add("hidden");
          e.stopPropagation();
          return;
        }
      }
      if (e.key === "Enter" && !e.shiftKey && !e.altKey) {
        e.preventDefault();
        sendMessage();
      }
    };

    // Global keyboard shortcuts
    document.addEventListener("keydown", (e) => {
      if ($("agent-panel").open || $("library-panel").open) return;
      if (e.isComposing) return;
      if ((e.ctrlKey || e.metaKey) && ["p", "k"].includes(e.key.toLowerCase())) {
        e.preventDefault();
        openPalette();
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "f") {
        e.preventDefault();
        openSearchBar();
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "o") {
        e.preventDefault();
        $("btn-toggle-tools").click();
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "b") {
        e.preventDefault();
        $("btn-toggle-sidebar").click();
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "q") {
        e.preventDefault();
        $("btn-queue-msg").click();
      } else if (e.shiftKey && e.key === "Tab" && e.target === composer) {
        e.preventDefault();
        const cur = Boolean(state.data && state.data.active_conversation && state.data.active_conversation.plan);
        setPlanMode(!cur);
      } else if (e.key === "Escape") {
        const openModals = document.querySelectorAll(".modal-backdrop:not(.hidden)");
        if (openModals.length) {
          closeAllModals();
        } else if (narrow.matches && document.querySelector(".sidebar:not(.collapsed), .inspector:not(.collapsed)")) {
          resetPanels();
        } else if (state.data && state.data.active_job) {
          $("btn-stop").click();
        }
      }
    });

    // Inspector tabs
    document.querySelectorAll(".tab-btn").forEach((b) => {
      b.onclick = () => switchTab(b.dataset.tab);
    });
    $("btn-refresh-diff").onclick = () => loadDiffTab();
    $("btn-refresh-files").onclick = () => loadFilesTab();
    $("btn-refresh-status").onclick = () => refreshBootstrap(true);
    $("btn-refresh-tasks").onclick = () => refreshBootstrap();
    $("task-filter").oninput = () => {
      state.taskLimit = 30;
      state.taskRequest++;
      renderTasksTab();
    };
    $("btn-copy-transcript").onclick = () => copyTranscript();

    // Modal close buttons
    document.querySelectorAll(".modal-close").forEach((btn) => {
      btn.onclick = () => closeModal(btn.dataset.close);
    });
    document.querySelectorAll(".modal-backdrop").forEach((bg) => {
      bg.onclick = (e) => {
        if (e.target === bg) bg.classList.add("hidden");
      };
    });

    // Search bar
    $("search-input").oninput = (e) => {
      state.searchQuery = e.target.value;
      applySearchHighlight();
    };
    $("btn-search-next").onclick = () => {
      if (!state.searchHits.length) return;
      state.searchIndex = (state.searchIndex + 1) % state.searchHits.length;
      updateSearchUI();
    };
    $("btn-search-prev").onclick = () => {
      if (!state.searchHits.length) return;
      state.searchIndex = (state.searchIndex - 1 + state.searchHits.length) % state.searchHits.length;
      updateSearchUI();
    };
    $("btn-search-close").onclick = () => {
      $("search-bar").classList.add("hidden");
      state.searchQuery = "";
      state.searchHits = [];
    };

    // Palette
    $("palette-input").oninput = (e) => renderPalette(e.target.value);
    $("palette-list").onclick = (e) => {
      const item = e.target.closest(".ac-item");
      if (!item) return;
      closeModal("modal-palette");
      handleSlashCommand(item.dataset.cmd);
    };

    // Settings & Providers
    $("f-cred-mode").onchange = updateCredInputUI;
    $("btn-reset-provider-form").onclick = resetProviderForm;
    $("btn-save-prefs").onclick = async () => {
      try {
        await api("POST", "/api/settings/consent", {
          api_consent: $("pref-api-consent").checked,
          spending_usd: $("pref-spending").value.trim() || null,
        });
        toast("Tercihler kaydedildi.", "success");
      } catch (e) {
        toast(e.message, "error");
      }
    };
    $("btn-probe-active").onclick = async () => {
      try {
        const res = await api("POST", "/api/settings/provider/probe", {});
        toast(res.message, res.reachable ? "success" : "error");
      } catch (e) {
        toast(e.message, "error");
      }
    };
    const localSetup=$("local-setup");
    function localPreview() {
      const alias=$("local-alias").value, port=Number($("local-port").value);
      const kind=$("local-kind").value, context=Number($("local-context").value), idle=Number($("local-idle").value);
      const valid=/^[a-zA-Z0-9][a-zA-Z0-9_.-]{0,95}$/.test(alias) &&
        Number.isInteger(port) && port>=1024 && port<=65535 &&
        Number.isInteger(idle) && idle>=2 && idle<=3600 &&
        ["chat","qwen3","bge_m3"].includes(kind) && [512,1024,2048,4096,8192].includes(context);
      $("local-instructions").hidden=!valid;
      $("local-guide").hidden=valid;
      $("local-command").textContent="";
      if(!valid)return;
      $("local-command").textContent=`./melissa local-server --server "/tam/yol/llama-server" --model "/tam/yol/model.gguf" --alias ${alias} --kind ${kind} --port ${port} --context ${context} --idle-seconds ${idle}`;
      $("local-fill").hidden=kind!=="chat";
      $("local-info").textContent="Boşta kalınca model belleği bırakır. İlk yanıt gecikebilir. Ctrl+C ile kapat. "+
        (kind==="chat"?"Formu doldurduktan sonra API kullanım onayını ve tüm alanları kontrol edip ayrıca kaydet.":
        "Arşivde anlam aramasını aç. Burada belirlediğin ad, biçim ve bağlantı noktasını kullan.");
      return {alias,kind,port,context};
    }
    localSetup.oninput=localPreview;
    $("local-copy").onclick=async()=>{
      if(!localPreview())return;
      try{
        await navigator.clipboard.writeText($("local-command").textContent);
        toast("Komut kopyalandı. Örnek yolları değiştirmeyi unutma.","success");
      } catch {toast("Komut metnini seçip kopyalayabilirsin.","error");}
    };
    $("local-fill").onclick=()=>{
      const spec=localPreview();
      if(!spec || spec.kind!=="chat")return;
      if((state.editProviderIndex!=null || $("f-cred-value").value || $("f-model").value || $("f-base-url").value) &&
        !confirm("Sağlayıcı formundaki kaydedilmemiş değerler temizlensin mi?"))return;
      resetProviderForm();
      document.querySelectorAll(".preset-chip.active").forEach(el=>el.classList.remove("active"));
      $("f-provider-id").value="local";
      $("f-base-url").value="http://127.0.0.1:"+spec.port+"/v1";
      $("f-cred-mode").value="none";
      $("f-model").value=spec.alias;
      $("f-context").value=String(spec.context);
      $("f-output").value=String(Math.min(1024,spec.context/4));
      $("f-in-price").value=$("f-out-price").value="0";
      updateCredInputUI();
      $("f-model").focus();
      $("btn-save-provider").scrollIntoView({block:"nearest"});
    };
    $("btn-save-provider").onclick = async () => {
      const mode = $("f-cred-mode").value;
      const val = $("f-cred-value").value.trim();
      const payload = {
        provider_id: $("f-provider-id").value.trim(),
        protocol: $("f-protocol").value,
        base_url: $("f-base-url").value.trim(),
        credential_mode: mode,
        api_key: mode === "stored" ? val : undefined,
        env_name: mode === "env" ? val : undefined,
        key_file: mode === "file" ? val : undefined,
        model: $("f-model").value.trim(),
        context_tokens: parseInt($("f-context").value, 10) || 128000,
        max_output_tokens: parseInt($("f-output").value, 10) || 8192,
        json_object: $("f-json-obj").checked,
        native_json_schema: $("f-json-schema").checked,
        vision: $("f-vision").checked,
        input_usd_per_1m: $("f-in-price").value.trim() || undefined,
        output_usd_per_1m: $("f-out-price").value.trim() || undefined,
        edit_index: state.editProviderIndex,
        config_id: state.editProviderConfig ?? undefined,
        api_consent: $("pref-api-consent").checked,
      };
      try {
        await api("POST", "/api/settings/provider/save", payload);
        resetProviderForm();
        await refreshBootstrap(true);
        renderProvidersList();
        toast("Sağlayıcı kaydedildi ve seçildi.", "success");
      } catch (e) {
        toast(e.message, "error");
      }
    };

    $("presets-grid").onclick = (e) => {
      const btn = e.target.closest(".preset-chip");
      if (!btn) return;
      document.querySelectorAll(".preset-chip").forEach((c) => c.classList.remove("active"));
      btn.classList.add("active");
      const idx = btn.dataset.preset;
      if (idx === "custom") {
        $("f-provider-id").value = "custom";
        $("f-protocol").value = "openai_chat_completions";
        $("f-base-url").value = "";
        $("f-cred-mode").value = "stored";
      } else {
        const p = state.data.presets[parseInt(idx, 10)];
        if (!p) return;
        $("f-provider-id").value = p.id;
        $("f-protocol").value = p.protocol;
        $("f-base-url").value = p.base;
        $("f-cred-mode").value = p.env ? "stored" : "none";
      }
      updateCredInputUI();
    };

    $("providers-list").onclick = async (e) => {
      const config_id = e.target.closest(".provider-row")?.dataset.config;
      if (!config_id) return;
      const sel = e.target.closest(".prov-select-btn");
      if (sel) {
        const idx = parseInt(sel.dataset.idx, 10);
        try {
          await api("POST", "/api/settings/provider/select", { index: idx, config_id });
          await refreshBootstrap(true);
          renderProvidersList();
          toast("Aktif model değiştirildi.", "success");
        } catch (err) {
          if (err.kind === "confirm_cross_provider" && confirm(err.message)) {
            try {
              await api("POST", "/api/settings/provider/select", { index: idx, config_id, confirm_cross_provider: true });
            } catch (e) {
              toast(e.message, "error");
              return;
            }
            await refreshBootstrap(true);
            renderProvidersList();
            toast("Aktif model değiştirildi.", "success");
          } else {
            toast(err.message, "error");
          }
        }
        return;
      }
      const mod = e.target.closest(".prov-models-btn");
      if (mod) {
        const idx = parseInt(mod.dataset.idx, 10);
        try {
          const res = await api("POST", "/api/settings/provider/models", { index: idx, config_id });
          state.fetchedModels = res.models || [];
          state.fetchedModelsTargetIndex = idx;
          state.fetchedModelsConfig = config_id;
          renderFetchedModels("");
          openModal("modal-models");
        } catch (err) {
          toast(err.message, "error");
        }
        return;
      }
      const ed = e.target.closest(".prov-edit-btn");
      if (ed) {
        const idx = parseInt(ed.dataset.idx, 10);
        const p = state.data.providers[idx];
        if (p?.config_id !== config_id) return toast("Ayarlar değişti. Listeyi yenile.", "error");
        state.editProviderIndex = idx;
        state.editProviderConfig = config_id;
        $("provider-form-title").textContent = "Sağlayıcıyı Düzenle: " + p.provider_id;
        $("btn-reset-provider-form").classList.remove("hidden");
        $("opt-cred-keep").disabled = false;
        $("f-provider-id").value = p.provider_id;
        $("f-protocol").value = p.protocol;
        $("f-base-url").value = p.endpoint;
        $("f-cred-mode").value = "keep";
        $("f-model").value = p.model;
        $("f-context").value = p.context_tokens;
        $("f-output").value = p.max_output_tokens;
        $("f-json-obj").checked = Boolean(p.json_object);
        $("f-json-schema").checked = Boolean(p.native_json_schema);
        $("f-vision").checked = Boolean(p.vision);
        updateCredInputUI();
        return;
      }
      const del = e.target.closest(".prov-del-btn");
      if (del) {
        const idx = parseInt(del.dataset.idx, 10);
        if (!confirm("Bu sağlayıcı yapılandırmasını silmek istiyor musun?")) return;
        try {
          await api("POST", "/api/settings/provider/remove", { index: idx, config_id });
          await refreshBootstrap(true);
          renderProvidersList();
          toast("Sağlayıcı silindi.", "success");
        } catch (err) {
          toast(err.message, "error");
        }
      }
    };

    $("models-filter").oninput = (e) => renderFetchedModels(e.target.value);
    $("models-list").onclick = (e) => {
      const row = e.target.closest(".model-row");
      if (!row) return;
      const id = row.dataset.id;
      const ctx = row.dataset.ctx;
      const out = row.dataset.out;
      const p = state.data.providers[state.fetchedModelsTargetIndex];
      if (!p || p.config_id !== state.fetchedModelsConfig) {
        closeModal("modal-models");
        return toast("Model listesi değişti. Sağlayıcıyı tekrar seç.", "error");
      }
      if (p) {
        state.editProviderIndex = state.fetchedModelsTargetIndex;
        state.editProviderConfig = p.config_id;
        $("f-in-price").value = "";
        $("f-out-price").value = "";
        $("opt-cred-keep").disabled = false;
        $("f-provider-id").value = p.provider_id;
        $("f-protocol").value = p.protocol;
        $("f-base-url").value = p.endpoint;
        $("f-cred-mode").value = "keep";
        $("f-model").value = id;
        if (ctx) $("f-context").value = ctx;
        if (out) $("f-output").value = out;
        updateCredInputUI();
      }
      closeModal("modal-models");
      toast("Model seçildi: " + id + ". Kaydet butonuna bas.");
    };

    // Workspace picker
    $("btn-apply-workspace").onclick = async () => {
      const path = $("f-workspace-path").value.trim();
      if (!path) return;
      try {
        await flushDraft();
        await api("POST", "/api/workspace/select", { path });
        closeModal("modal-workspace");
        state.currentTreePath = "";
        state.currentFile = null;
        await refreshBootstrap(true);
        if (state.activeTab === "files") loadFilesTab("");
        if (state.activeTab === "diff") loadDiffTab();
        toast("Çalışma klasörü bağlandı.", "success");
      } catch (e) {
        toast(e.message, "error");
      }
    };

    // Delegated clicks for dynamic lists
    $("conversation-list").onclick = async (e) => {
      const item = e.target.closest(".conv-item");
      if (!item) return;
      try {
        await flushDraft();
        await api("POST", "/api/chat/resume", { id: item.dataset.convId });
        if (narrow.matches) showPanel("sidebar", false);
        await refreshBootstrap();
      } catch (err) {
        toast(err.message, "error");
      }
    };

    $("messages-list").onclick = (e) => {
      const head = e.target.closest(".tool-head");
      if (head) {
        head.parentElement.classList.toggle("collapsed");
        return;
      }
      const copyBtn = e.target.closest(".copy-code-btn");
      if (copyBtn) {
        const code = decodeURIComponent(escape(atob(copyBtn.dataset.code)));
        navigator.clipboard.writeText(code).then(() => toast("Kod kopyalandı.", "success"));
        return;
      }
      const starter = e.target.closest(".starter-btn");
      if (starter) {
        if (starter.dataset.action === "settings") openSettingsModal();
        else if (starter.dataset.action === "workspace") openWorkspaceModal();
        else if (starter.dataset.action === "plan") {
          setPlanMode(true);
          $("composer-input").focus();
        }
        else if (starter.dataset.prompt) {
          $("composer-input").value = starter.dataset.prompt;
          saveDraft(starter.dataset.prompt);
          $("composer-input").focus();
          autoResizeComposer();
        }
      }
    };

    $("pending-interaction-host").onclick = async (e) => {
      const ans = e.target.closest(".pending-answer-btn");
      if (ans) {
        const inp = $("pending-interaction-host").querySelector(
          '.pending-answer-input[data-qid="' + ans.dataset.qid + '"]'
        );
        const answer = inp ? inp.value.trim() : "";
        if (!answer) return;
        try {
          await api("POST", "/api/execution/answer", {
            task_id: ans.dataset.task,
            question_id: ans.dataset.qid,
            answer,
          });
          toast("Yanıt gönderildi.", "success");
        } catch (err) {
          toast(err.message, "error");
        }
        return;
      }
      const scope = e.target.closest("#btn-approve-scope");
      if (scope) {
        try {
          await api("POST", "/api/execution/scope/approve", {
            task_id: scope.dataset.task,
            digest: scope.dataset.digest,
          });
          toast("Ek kapsam onaylandı.", "success");
        } catch (err) {
          toast(err.message, "error");
        }
      }
    };

    $("queue-strip").onclick = async (e) => {
      if (e.target.id === "btn-clear-queue") {
        await api("POST", "/api/chat/queue/clear", {});
        return;
      }
      const rm = e.target.closest(".queue-remove-btn");
      if (rm) {
        await api("POST", "/api/chat/queue/remove", { index: parseInt(rm.dataset.idx, 10) });
      }
    };

    $("project-search").onsubmit = e => {
      e.preventDefault();
      searchProject();
    };
    $("project-query").oninput = () => {
      state.fileRequest++;
      $("project-submit").disabled = false;
      if (state.searchResults || $("files-breadcrumb").textContent === "Yerel arama") {
        state.searchResults = null;
        $("files-content").textContent = "Güncel sonuçlar için Ara düğmesine bas.";
      }
      if (!$("project-query").value) loadFilesTab();
    };
    $("files-content").onclick = async (e) => {
      if (e.target.id === "tree-back") {
        $("project-query").value = "";
        state.currentFile = null;
        return loadFilesTab();
      }
      const dir = e.target.closest("[data-dir]");
      if (dir) {
        state.currentFile = null;
        loadFilesTab(dir.dataset.dir);
        return;
      }
      const file = e.target.closest("[data-file]");
      if (file) {
        const request = ++state.fileRequest;
        try {
          const query = new URLSearchParams({path: file.dataset.file});
          if (file.dataset.digest) {
            query.set("digest", file.dataset.digest);
            query.set("line", file.dataset.line);
          }
          const source = await api("GET", "/api/workspace/file?" + query.toString());
          if (request !== state.fileRequest) return;
          if (source.context) {
            $("files-content").innerHTML = renderSource(source);
          } else {
            state.currentFile = source;
            loadFilesTab(state.currentTreePath);
          }
        } catch (err) {
          if (request !== state.fileRequest) return;
          if (state.searchResults) {
            state.searchResults = null;
            $("files-content").textContent = "Kaynak güncel değil. Aramayı yenile.";
          }
          toast(err.message, "error");
        }
        return;
      }
      if (e.target.id === "btn-close-file") {
        if (state.searchResults) return renderSearchResults();
        state.currentFile = null;
        loadFilesTab(state.currentTreePath);
      } else if (e.target.id === "btn-mention-file") {
        const p = e.target.dataset.path;
        const inp = $("composer-input");
        inp.value = (inp.value ? inp.value + " " : "") + "@" + p + " ";
        if (narrow.matches) showPanel("inspector", false);
        inp.focus();
        saveDraft(inp.value);
        autoResizeComposer();
      }
    };

    $("diff-content").onclick = async (e) => {
      const stageButton = e.target.closest("#stage-preview,#stage-cancel,#stage-commit,#stage-cleanup");
      if (stageButton) return reviewStage(stageButton);
      const prev = e.target.closest(".undo-preview-btn");
      if (prev) {
        try {
          const request = ++state.undoRequest;
          state.undoPreview = null;
          renderDiffTab();
          const reviewed = await api("POST", "/api/undo/preview", {
            task_id: state.undoChanges.task_id, receipt_id: prev.dataset.rid
          });
          if (request !== state.undoRequest) return;
          if (reviewed.plan.task_id !== state.undoChanges.task_id ||
              reviewed.plan.request.receipts[0]?.receipt_id !== prev.dataset.rid || !reviewed.review_digest) {
            throw Error("Geri alma kaydı değişti. Listeyi yenile.");
          }
          state.undoPreview = reviewed;
          renderDiffTab();
        } catch (err) {
          toast(err.message, "error");
        }
        return;
      }
      if (e.target.id === "btn-confirm-undo" && state.undoPreview) {
        try {
          const review = state.undoPreview;
          state.undoPreview = null;
          state.undoRequest++;
          renderDiffTab();
          const result = await api("POST", "/api/undo/apply", {
            task_id: review.plan.task_id,
            receipt_id: review.plan.request.receipts[0].receipt_id,
            digest: review.review_digest,
          });
          if (result.outcome === "PASS") toast("Geri alma doğrulandı.", "success");
          else toast((result.outcome === "FAIL" ? "Geri alma başarısız. " :
            "Geri alma sonucu belirsiz. Tekrar denemeden önce dosyaları incele. ") + (result.reason || ""), "error");
          loadDiffTab();
        } catch (err) {
          toast(err.message, "error");
        }
      }
    };

    $("tasks-content").onclick = async (e) => {
      if (e.target.closest(".task-more-btn")) {
        state.taskLimit += 30;
        renderTasksTab();
        return;
      }
      const request = ++state.taskRequest;
      if (e.target.closest(".task-close-btn")) {
        state.selectedTaskDetail = null;
        renderTasksTab();
        return;
      }
      const insp = e.target.closest(".task-inspect-btn");
      if (insp) {
        try {
          const detail = await api("GET", "/api/tasks/detail?id=" + encodeURIComponent(insp.dataset.id));
          if (request !== state.taskRequest) return;
          state.selectedTaskDetail = detail;
          renderTasksTab();
          if (!state.selectedTaskDetail) {
            await refreshBootstrap();
            toast("Görev değişti. Güncel kaydı tekrar aç.");
          } else {
            $("tasks-content").scrollTop = 0;
          }
        } catch (err) {
          toast(err.message, "error");
        }
        return;
      }
      const res = e.target.closest(".task-resume-btn");
      if (res) {
        try {
          await api("POST", "/api/execution/resume", { task_id: res.dataset.id });
          toast("Görev devam ettiriliyor.", "success");
        } catch (err) {
          toast(err.message, "error");
        }
        return;
      }
      const can = e.target.closest(".task-cancel-btn");
      if (can) {
        try {
          if (!confirm("Bu görev için iptal talebi gönderilsin mi?")) return;
          const result = await api("POST", "/api/execution/cancel", { task_id: can.dataset.id });
          toast(result.state === "cancelled" ? "Görev iptal edildi." : "İptal talebi iletildi.");
          refreshBootstrap(true);
        } catch (err) {
          toast(err.message, "error");
        }
      }
    };
  }

  function renderFetchedModels(query) {
    const q = query.trim().toLowerCase();
    const list = state.fetchedModels.filter((m) => !q || m.id.toLowerCase().includes(q));
    $("models-list").innerHTML = list.length
      ? list
          .map(
            (m) =>
              '<div class="model-row" data-id="' + escapeHtml(m.id) + '" data-ctx="' + (m.context || "") + '" data-out="' + (m.output || "") + '">' +
              "<span>" + escapeHtml(m.id) + '</span><span class="muted-xs">' + (m.context ? m.context.toLocaleString("tr-TR") : "—") + "</span></div>"
          )
          .join("")
      : '<div class="muted-xs">Eşleşen model yok.</div>';
  }

  function updateAutocomplete(val) {
    const pop = $("autocomplete-popover");
    if (val.startsWith("/") && !val.includes(" ") && !val.includes("\n")) {
      const cmds = (state.data && state.data.commands) || [];
      const matches = cmds.filter((c) => c.name.startsWith(val));
      if (matches.length) {
        state.acMode = "cmd";
        state.acItems = matches;
        state.acIndex = 0;
        renderAutocomplete();
        pop.classList.remove("hidden");
        return;
      }
    }
    pop.classList.add("hidden");
    state.acItems = [];
  }

  function renderAutocomplete() {
    const pop = $("autocomplete-popover");
    pop.innerHTML = state.acItems
      .map(
        (c, i) =>
          '<div class="ac-item' + (i === state.acIndex ? " active" : "") + '" data-idx="' + i + '">' +
          '<span class="ac-cmd">' + escapeHtml(c.name) + '</span><span class="ac-desc">' + escapeHtml(c.description) + "</span></div>"
      )
      .join("");
    pop.onclick = (e) => {
      const it = e.target.closest(".ac-item");
      if (it) applyAutocomplete(state.acItems[parseInt(it.dataset.idx, 10)]);
    };
  }

  function applyAutocomplete(item) {
    if (!item) return;
    $("composer-input").value = item.name + (item.name === "/plan" ? " " : "");
    $("autocomplete-popover").classList.add("hidden");
    state.acItems = [];
    $("composer-input").focus();
  }

  // ---- Init ----
  bindEvents();
  updateCredInputUI();
  async function startView() {
    state.started = true;
    await refreshBootstrap();
    if (state.activeTab === "diff") loadDiffTab();
  }
  connectSSE();
  // Bootstrap once when the event stream is ready. Keep offline diagnostics
  // available if the stream fails before its initial ready notification.
  setTimeout(() => { if (!state.started) startView(); }, 1200);
})();
