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
    activeTab: "diff",
    toolsExpanded: false,
    searchQuery: "",
    searchHits: [],
    searchIndex: -1,
    currentTreePath: "",
    currentFile: null,
    diffData: null,
    undoChanges: null,
    undoPreview: null,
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
    try {
      state.data = await api("GET", "/api/bootstrap");
      renderAll();
    } catch (e) {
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
          '<div class="conv-meta"><span>' + escapeHtml(c.model) + "</span><span>· " + c.message_count + " msg</span>" + badges.join("") + "</div>" +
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
        '<div class="banner banner-info"><span>Başlamak için bir model sağlayıcısı ve API anahtarı yapılandır (13 hazır sağlayıcı veya özel/yerel sunucu).</span><button class="btn btn-primary btn-xs" id="banner-open-settings">Sağlayıcı Ekle</button></div>'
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

  function renderMessages() {
    const list = $("messages-list");
    const d = state.data;
    const conv = d.active_conversation;
    const msgs = conv ? conv.messages || [] : [];
    const job = d.active_job;
    const notices = d.notices || [];

    if (!msgs.length && !job && !notices.length) {
      list.innerHTML =
        '<div class="welcome-card">' +
        '<h2 class="welcome-title">Melissa Agent Workbench</h2>' +
        '<p class="welcome-sub">Model öneri üretir; dosya erişimi, yetki, doğrulama ve kabul kontrolü yerel host çekirdeğinde kalır.</p>' +
        '<div class="starter-grid">' +
        '<button class="starter-btn" data-prompt="Bu projenin mimarisini özetle ve kritik dosyaları listele.">Mimariyi İncele<small>Salt okunur keşif ve özet</small></button>' +
        '<button class="starter-btn" data-prompt="/plan ">Plan Modunda Tasarla<small>Yazma yetkisi olmadan adım adım plan</small></button>' +
        '<button class="starter-btn" data-action="settings">Sağlayıcı &amp; Model Ayarla<small>13 hazır sağlayıcı veya özel/yerel uç nokta</small></button>' +
        '<button class="starter-btn" data-action="workspace">Çalışma Klasörü Bağla<small>Proje dosyalarını ve Doctor durumunu gör</small></button>' +
        "</div></div>";
      return;
    }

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

    // Sync saved draft when switching conversations or restoring into an empty input.
    const input = $("composer-input");
    const convId = conv ? conv.id : null;
    if (convId !== state.lastRenderedConvId) {
      state.lastRenderedConvId = convId;
      input.value = (conv && conv.draft) || "";
      autoResizeComposer();
    } else if (conv && conv.draft && !input.value) {
      input.value = conv.draft;
      autoResizeComposer();
    }
  }

  // ---- Right Inspector Tabs ----
  async function loadDiffTab() {
    const el = $("diff-content");
    el.innerHTML = '<div class="muted-xs">Yükleniyor...</div>';
    try {
      const [diffData, undoData] = await Promise.all([
        api("GET", "/api/diff"),
        api("GET", "/api/undo/changes").catch(() => ({ receipts: [] })),
      ]);
      state.diffData = diffData;
      state.undoChanges = undoData;
      renderDiffTab();
    } catch (e) {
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

  function renderDiffTab() {
    const el = $("diff-content");
    const d = state.diffData;
    if (!d) {
      el.innerHTML = '<div class="muted-xs">Değişiklikleri görmek için Yenile’ye bas.</div>';
      return;
    }
    let html = "";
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

  async function loadFilesTab(path = state.currentTreePath) {
    const el = $("files-content");
    el.innerHTML = '<div class="muted-xs">Yükleniyor...</div>';
    try {
      const data = await api("GET", "/api/workspace/tree?path=" + encodeURIComponent(path || ""));
      state.currentTreePath = data.path || "";
      $("files-breadcrumb").textContent = data.workspace
        ? (data.path ? "/" + data.path : "/")
        : "Proje seçilmedi";
      let html = "";
      if (!data.workspace) {
        el.innerHTML = '<div class="muted-xs">Dosyaları görmek için üst çubuktan bir çalışma klasörü bağla.</div>';
        return;
      }
      if (state.currentFile) {
        const f = state.currentFile;
        html +=
          '<div class="file-viewer mb-8">' +
          '<div class="file-viewer-head"><span>' + escapeHtml(f.path) + '</span><div><button class="btn btn-ghost btn-xs" id="btn-mention-file" data-path="' + escapeHtml(f.path) + '">@Ekle</button><button class="btn btn-ghost btn-xs" id="btn-close-file">✕</button></div></div>' +
          '<pre class="file-viewer-body">' +
          (f.binary ? "[İkili dosya — " + formatBytes(f.size) + "]" : escapeHtml(f.content || "")) +
          "</pre></div>";
      }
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

  function renderTasksTab() {
    const el = $("tasks-content");
    if (state.data?.tasks?.unavailable) {
      el.textContent = "Görev deposu şu anda okunamıyor. Kaydı yenile.";
      return;
    }
    const tasks = state.data?.tasks?.tasks || [];
    let html = "";
    if (!tasks.length) {
      html += '<div class="muted-xs">Henüz native görev kaydı yok.</div>';
    } else {
      for (const t of tasks.slice(0, 30)) {
        const id = t.task_id || t.id || "";
        const goal = t.goal || "";
        const st = t.state || t.status || "";
        html +=
          '<div class="provider-row"><div><div class="conv-title">' + escapeHtml(id) + '</div><div class="muted-xs">' + escapeHtml(goal.slice(0, 70)) + ' · ' + escapeHtml(st) + '</div></div>' +
          '<div class="provider-actions">' +
          '<button class="btn btn-ghost btn-xs task-inspect-btn" data-id="' + escapeHtml(id) + '">İncele</button>' +
          '<button class="btn btn-secondary btn-xs task-resume-btn" data-id="' + escapeHtml(id) + '">Sürdür</button>' +
          '<button class="btn btn-ghost btn-xs task-cancel-btn" data-id="' + escapeHtml(id) + '">İptal</button>' +
          "</div></div>";
      }
    }
    if (state.selectedTaskDetail) {
      html +=
        '<div class="card mt-10"><div class="card-title">Görev Ayrıntısı</div><pre class="status-pre mt-10">' +
        escapeHtml(JSON.stringify(state.selectedTaskDetail, null, 2)) + "</pre></div>";
    }
    el.innerHTML = html;
  }

  // ---- Actions ----
  async function sendMessage(overrideText = null) {
    const input = $("composer-input");
    const raw = (overrideText !== null ? overrideText : input.value).trim();
    if (!raw) return;

    // Handle slash commands directly!
    if (raw.startsWith("/")) {
      const handled = await handleSlashCommand(raw);
      if (handled) {
        if (overrideText === null) {
          input.value = "";
          autoResizeComposer();
          saveDraft("");
        }
        return;
      }
    }

    if (overrideText === null) {
      input.value = "";
      autoResizeComposer();
    }
    try {
      await api("POST", "/api/chat/send", { text: raw });
    } catch (e) {
      toast(e.message, "error");
    }
  }

  async function handleSlashCommand(raw) {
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
        await setPlanMode(true);
        await api("POST", "/api/chat/send", { text: arg, plan: true });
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
          await api("POST", "/api/chat/queue/add", { text: arg });
          toast("Kuyruğa eklendi.", "success");
        } else {
          toast("Bekleyen mesaj: " + ((state.data && state.data.queue && state.data.queue.length) || 0));
        }
        return true;
      case "/compact":
        await api("POST", "/api/chat/send", { text: "/compact" });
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
      await api("POST", "/api/chat/new", {});
      $("composer-input").value = "";
      autoResizeComposer();
      toast("Yeni konuşma açıldı.", "success");
    } catch (e) {
      toast(e.message, "error");
    }
  }

  async function openApplyModal() {
    try {
      const contract = await api("POST", "/api/execution/prepare", {});
      state.pendingApproval = contract;
      const paths = (contract.paths || []).map((p) => "<li><code>" + escapeHtml(p) + "</code></li>").join("");
      const checks = (contract.checks || [])
        .map((c) => "<li><code>" + escapeHtml(c.id + ": " + c.executable + " " + (c.argv || []).join(" ")) + "</code></li>")
        .join("");
      $("approval-body").innerHTML =
        '<div class="card"><div class="card-title">Görev Özeti</div><p class="muted-sm">' + escapeHtml(contract.summary || contract.goal) + "</p></div>" +
        '<div class="card"><div class="card-title">İzin Verilen Yazma Dosyaları</div><ul>' + (paths || "<li>Yok (salt okunur)</li>") + "</ul></div>" +
        '<div class="card"><div class="card-title">Doğrulama Komutları</div><ul>' + (checks || "<li>Yok</li>") + "</ul></div>" +
        '<div class="card"><div class="card-title">Onay Özeti (Digest)</div><div class="muted-xs" style="font-family:var(--font-mono);word-break:break-all;">' +
        escapeHtml(contract.approval && contract.approval.digest) + "</div></div>";
      openModal("modal-approval");
    } catch (e) {
      toast(e.message, "error");
    }
  }

  async function shutdownApp() {
    try {
      await api("POST", "/api/shutdown", {});
      toast("Melissa GUI kapatılıyor...", "info");
      if (state.sse) state.sse.close();
    } catch (e) {
      toast(e.message, "error");
    }
  }

  function saveDraft(val) {
    clearTimeout(state.draftTimer);
    state.draftTimer = setTimeout(() => {
      api("POST", "/api/chat/draft", { draft: val }).catch(() => {});
    }, 350);
  }

  function autoResizeComposer() {
    const el = $("composer-input");
    el.style.height = "auto";
    el.style.height = Math.min(200, Math.max(36, el.scrollHeight)) + "px";
  }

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
          '<div class="provider-row ' + (p.active ? "active" : "") + '">' +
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

  function switchTab(tab) {
    state.activeTab = tab;
    $("inspector").classList.remove("collapsed");
    $("btn-toggle-inspector").classList.add("active");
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
      $("sse-label").textContent = "Host bağlı (canlı)";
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
    es.addEventListener("state_changed", () => {
      refreshBootstrap(true);
      if (state.activeTab === "diff") loadDiffTab();
    });

    es.onerror = () => {
      $("sse-dot").className = "status-dot error";
      $("sse-label").textContent = "Yeniden bağlanıyor...";
    };
  }

  // ---- Event Wiring ----
  function bindEvents() {
    $("btn-toggle-sidebar").onclick = () => $("sidebar").classList.toggle("collapsed");
    $("btn-toggle-inspector").onclick = () => {
      const collapsed = $("inspector").classList.toggle("collapsed");
      $("btn-toggle-inspector").classList.toggle("active", !collapsed);
    };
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
    $("btn-queue-msg").onclick = async () => {
      const text = $("composer-input").value.trim();
      if (!text) return;
      try {
        await api("POST", "/api/chat/queue/add", { text });
        $("composer-input").value = "";
        autoResizeComposer();
        toast("Mesaj kuyruğa eklendi.", "success");
      } catch (e) {
        toast(e.message, "error");
      }
    };
    $("btn-apply-proposal").onclick = () => openApplyModal();
    $("btn-confirm-approval").onclick = async () => {
      const c = state.pendingApproval;
      if (!c) return;
      try {
        await api("POST", "/api/execution/approve", {
          task_id: c.task_id,
          request_id: c.approval.request_id,
          digest: c.approval.digest,
        });
        closeModal("modal-approval");
        toast("Görev onaylandı ve başlatıldı.", "success");
      } catch (e) {
        toast(e.message, "error");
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
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "p") {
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
      } else if (e.shiftKey && e.key === "Tab") {
        e.preventDefault();
        const cur = Boolean(state.data && state.data.active_conversation && state.data.active_conversation.plan);
        setPlanMode(!cur);
      } else if (e.key === "Escape") {
        const openModals = document.querySelectorAll(".modal-backdrop:not(.hidden)");
        if (openModals.length) {
          closeAllModals();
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
    $("btn-refresh-tasks").onclick = () => refreshBootstrap(true);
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
      const sel = e.target.closest(".prov-select-btn");
      if (sel) {
        const idx = parseInt(sel.dataset.idx, 10);
        try {
          await api("POST", "/api/settings/provider/select", { index: idx });
          await refreshBootstrap(true);
          renderProvidersList();
          toast("Aktif model değiştirildi.", "success");
        } catch (err) {
          if (err.kind === "confirm_cross_provider" && confirm(err.message)) {
            await api("POST", "/api/settings/provider/select", { index: idx, confirm_cross_provider: true });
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
          const res = await api("POST", "/api/settings/provider/models", { index: idx });
          state.fetchedModels = res.models || [];
          state.fetchedModelsTargetIndex = idx;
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
        if (!p) return;
        state.editProviderIndex = idx;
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
          await api("POST", "/api/settings/provider/remove", { index: idx });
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
      if (p) {
        state.editProviderIndex = state.fetchedModelsTargetIndex;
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
        await api("POST", "/api/chat/resume", { id: item.dataset.convId });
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
        else if (starter.dataset.prompt) {
          $("composer-input").value = starter.dataset.prompt;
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

    $("files-content").onclick = async (e) => {
      const dir = e.target.closest("[data-dir]");
      if (dir) {
        state.currentFile = null;
        loadFilesTab(dir.dataset.dir);
        return;
      }
      const file = e.target.closest("[data-file]");
      if (file) {
        try {
          state.currentFile = await api("GET", "/api/workspace/file?path=" + encodeURIComponent(file.dataset.file));
          loadFilesTab(state.currentTreePath);
        } catch (err) {
          toast(err.message, "error");
        }
        return;
      }
      if (e.target.id === "btn-close-file") {
        state.currentFile = null;
        loadFilesTab(state.currentTreePath);
      } else if (e.target.id === "btn-mention-file") {
        const p = e.target.dataset.path;
        const inp = $("composer-input");
        inp.value = (inp.value ? inp.value + " " : "") + "@" + p + " ";
        inp.focus();
        autoResizeComposer();
      }
    };

    $("diff-content").onclick = async (e) => {
      const prev = e.target.closest(".undo-preview-btn");
      if (prev) {
        try {
          state.undoReceiptId = prev.dataset.rid;
          state.undoPreview = await api("POST", "/api/undo/preview", { receipt_id: prev.dataset.rid });
          renderDiffTab();
        } catch (err) {
          toast(err.message, "error");
        }
        return;
      }
      if (e.target.id === "btn-confirm-undo" && state.undoPreview) {
        try {
          const reqObj =
            (state.undoPreview.plan && state.undoPreview.plan.request) ||
            state.undoPreview.request;
          const rid =
            (reqObj && reqObj.receipts && reqObj.receipts[0] && reqObj.receipts[0].receipt_id) ||
            state.undoReceiptId ||
            "";
          await api("POST", "/api/undo/apply", {
            receipt_id: rid,
            digest:
              state.undoPreview.review_digest ||
              state.undoPreview.digest ||
              state.undoPreview.approval_digest,
          });
          state.undoPreview = null;
          toast("Geri alma uygulandı.", "success");
          loadDiffTab();
        } catch (err) {
          toast(err.message, "error");
        }
      }
    };

    $("tasks-content").onclick = async (e) => {
      const insp = e.target.closest(".task-inspect-btn");
      if (insp) {
        try {
          state.selectedTaskDetail = await api("GET", "/api/tasks/detail?id=" + encodeURIComponent(insp.dataset.id));
          renderTasksTab();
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
          await api("POST", "/api/execution/cancel", { task_id: can.dataset.id });
          toast("Görev iptal edildi.", "success");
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
  connectSSE();
  refreshBootstrap().then(() => {
    loadDiffTab();
  });
})();
