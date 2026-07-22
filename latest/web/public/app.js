// ============================================================
// Sentinel Dashboard v4.2 — Frontend Logic
// ============================================================

(function() {
  'use strict';

  // ============================================================
  // STATE
  // ============================================================
  const state = {
    screen: 'launcher',        // launcher | running | results
    selectedProfile: null,
    activeProfile: null,
    gamingMode: null,
    options: {},
    ws: null,
    wsReconnectTimer: null,
    connected: false,
    reconnectAttempts: 0,
    accessToken: new URLSearchParams(window.location.search).get('token') || '',
    runId: sessionStorage.getItem('sentinelRunId'),
    lastSeq: 0,
    pendingStart: false,
    running: false,
    // Execution state
    logs: [],
    steps: [],
    results: [],
    findings: [],
    iocFindings: [],
    sections: { current: 0, total: 9 },
    progress: { completed: 0, total: 0 },
    counters: { ok: 0, warn: 0, err: 0, skip: 0, info: 0 },
    scores: { Security: 100, Performance: 100, Reliability: 100, Storage: 100 },
    globalScore: null,
    doneData: null,
    finalReport: null,
    exitData: null,
    progressDone: false,
    startTime: null,
    elapsedTimer: null
  };

  const CUSTOM_OPTIONS = [
    { id: 'skipUpdates',      label: 'Sauter les mises à jour',           default: false },
    { id: 'skipDefrag',       label: 'Sauter la défragmentation',         default: false },
    { id: 'skipNetworkReset', label: 'Sauter le reset réseau',            default: false },
    { id: 'skipBrowserCache', label: 'Sauter le nettoyage navigateurs',   default: false },
    { id: 'skipCis',          label: 'Sauter le benchmark CIS',           default: false },
    { id: 'skipIoc',          label: 'Sauter la détection IOC',           default: false },
    { id: 'forceRAMFlush',    label: 'Forcer le flush RAM (opt-in)',      default: false },
    { id: 'dryRun',           label: 'Mode DRY-RUN (simulation)',         default: false }
  ];

  // ============================================================
  // INIT
  // ============================================================
  document.addEventListener('DOMContentLoaded', () => {
    bindStaticActions();
    setupGamingControls();
    loadProfiles();
    loadLastRun();
    buildCustomOptions();
    connectWebSocket();
    setupFilters();
    updateFooterTime();
    setInterval(updateFooterTime, 30000);
    updateConnectionUI();
  });

  // ============================================================
  // SCREEN MANAGEMENT
  // ============================================================
  function showScreen(name) {
    state.screen = name;
    document.querySelectorAll('.screen').forEach(s => s.classList.remove('active'));
    const el = document.getElementById('screen-' + name);
    if (el) el.classList.add('active');
    window.scrollTo({ top: 0, behavior: 'smooth' });
  }

  window.goToLauncher = function() {
    resetState();
    state.runId = null;
    state.lastSeq = 0;
    sessionStorage.removeItem('sentinelRunId');
    showScreen('launcher');
  };

  function resetState() {
    state.logs = [];
    state.steps = [];
    state.results = [];
    state.findings = [];
    state.iocFindings = [];
    state.sections = { current: 0, total: 9 };
    state.progress = { completed: 0, total: 0 };
    state.counters = { ok: 0, warn: 0, err: 0, skip: 0, info: 0 };
    state.scores = { Security: 100, Performance: 100, Reliability: 100, Storage: 100 };
    state.globalScore = null;
    state.doneData = null;
    state.finalReport = null;
    state.exitData = null;
    state.progressDone = false;
    state.pendingStart = false;
    state.running = false;
    state.options = {};
    state.activeProfile = null;
    state.gamingMode = null;
    state.startTime = null;
    if (state.elapsedTimer) clearInterval(state.elapsedTimer);
    state.elapsedTimer = null;
  }

  // ============================================================
  // WEBSOCKET
  // ============================================================
  function connectWebSocket() {
    if (!/^[a-f0-9]{64}$/i.test(state.accessToken)) {
      state.connected = false;
      updateConnectionUI('Jeton d’accès absent ou invalide');
      return;
    }
    const protocol = location.protocol === 'https:' ? 'wss:' : 'ws:';
    const params = new URLSearchParams({ token: state.accessToken });
    if (state.runId) params.set('resume', state.runId);
    const url = `${protocol}//${location.host}/ws?${params}`;
    
    try {
      state.ws = new WebSocket(url);
    } catch (e) {
      console.error('WebSocket connection failed:', e);
      scheduleReconnect();
      return;
    }

    state.ws.onopen = () => {
      console.log('[WS] Connected');
      state.connected = true;
      state.reconnectAttempts = 0;
      updateConnectionUI();
      if (state.wsReconnectTimer) {
        clearTimeout(state.wsReconnectTimer);
        state.wsReconnectTimer = null;
      }
    };

    state.ws.onmessage = (event) => {
      try {
        const data = JSON.parse(event.data);
        handleEvent(data);
      } catch (e) {
        console.error('[WS] Parse error:', e);
      }
    };

    state.ws.onclose = () => {
      console.log('[WS] Disconnected');
      state.connected = false;
      updateConnectionUI(state.running ? 'Connexion interrompue — reconnexion…' : 'Serveur déconnecté — reconnexion…');
      scheduleReconnect();
    };

    state.ws.onerror = () => {};
  }

  function scheduleReconnect() {
    if (!state.wsReconnectTimer) {
      state.reconnectAttempts++;
      const delay = Math.min(1000 * (2 ** Math.min(state.reconnectAttempts - 1, 4)), 15000);
      state.wsReconnectTimer = setTimeout(() => {
        state.wsReconnectTimer = null;
        connectWebSocket();
      }, delay);
    }
  }

  function wsSend(data) {
    if (state.ws && state.ws.readyState === WebSocket.OPEN) {
      state.ws.send(JSON.stringify(data));
      return true;
    }
    updateConnectionUI('Action impossible: serveur déconnecté');
    return false;
  }

  function apiUrl(route) {
    const url = new URL(route, window.location.origin);
    url.searchParams.set('token', state.accessToken);
    return url;
  }

  function apiFetch(route) {
    return fetch(apiUrl(route), {
      credentials: 'omit',
      cache: 'no-store',
      referrerPolicy: 'no-referrer'
    }).then(response => {
      if (!response.ok) throw new Error(`HTTP ${response.status}`);
      return response.json();
    });
  }

  function updateConnectionUI(message) {
    const status = document.getElementById('connection-status');
    if (status) {
      status.classList.toggle('connected', state.connected);
      status.classList.toggle('disconnected', !state.connected);
      status.textContent = message || (state.connected ? '● Serveur connecté' : '● Connexion au serveur…');
    }
    const launch = document.getElementById('btn-launch');
    if (launch) launch.disabled = !state.connected || !state.selectedProfile || state.running || state.pendingStart;
    const stop = document.getElementById('btn-stop');
    if (stop) stop.disabled = !state.connected || !state.running;
  }

  // ============================================================
  // EVENT HANDLER
  // ============================================================
  function handleEvent(data) {
    if (!data || typeof data !== 'object' || typeof data.type !== 'string') return;

    if (data.type !== 'connected' && data.runId) {
      if (data.type === 'started' && state.runId !== data.runId) {
        resetState();
        state.runId = data.runId;
        state.lastSeq = 0;
        sessionStorage.setItem('sentinelRunId', data.runId);
      }
      if (!state.runId) {
        state.runId = data.runId;
        sessionStorage.setItem('sentinelRunId', data.runId);
      }
      if (data.runId !== state.runId) return;
      if (Number.isInteger(data.seq)) {
        if (data.seq <= state.lastSeq) return;
        state.lastSeq = data.seq;
      }
    }

    switch (data.type) {
      case 'connected':
        if (data.running) {
          if (state.runId !== data.runId) {
            resetState();
            state.lastSeq = 0;
          }
          state.runId = data.runId;
          sessionStorage.setItem('sentinelRunId', data.runId);
          state.running = true;
          state.activeProfile = normalizeProfile(data.profile);
          state.gamingMode = state.activeProfile === 'Gaming' ? normalizeGamingMode(data.gamingMode) : null;
          state.startTime = Date.parse(data.startedAt) || Date.now();
          startElapsedTimer();
          showScreen('running');
          setText('running-profile', `Profil: ${formatRunProfile(state.activeProfile, state.gamingMode)}`);
        } else if (state.pendingStart) {
          state.pendingStart = false;
          showScreen('launcher');
        }
        updateConnectionUI();
        break;

      case 'started':
        state.pendingStart = false;
        state.running = true;
        state.activeProfile = normalizeProfile(data.profile);
        state.gamingMode = state.activeProfile === 'Gaming'
          ? normalizeGamingMode(data.options?.gamingMode)
          : null;
        state.startTime = Date.parse(data.timestamp) || Date.now();
        startElapsedTimer();
        showScreen('running');
        setText('running-profile', `Profil: ${formatRunProfile(state.activeProfile, state.gamingMode)}`);
        updateConnectionUI();
        break;

      case 'log':
        addLog(data);
        break;

      case 'section':
        state.sections.current = finiteInteger(data.number, 0);
        state.sections.total = Math.max(1, finiteInteger(data.total, state.sections.total));
        document.getElementById('current-section').textContent = `Section ${state.sections.current}/${state.sections.total} — ${data.name || '—'}`;
        updateProgress();
        break;

      case 'step_start':
        addStep(data);
        document.getElementById('current-step').textContent = `► ${data.name}`;
        if (data.progress) {
          state.progress = data.progress;
          updateProgress();
        }
        break;

      case 'step_end':
        updateStep(data);
        if (data.progress) {
          state.progress = data.progress;
          updateProgress();
        }
        break;

      case 'result':
        addResult(data);
        break;

      case 'finding':
        if (data.kind === 'security') {
          state.findings.push(data);
          if (data.scores) state.scores = normalizeScores(data.scores);
        } else if (data.kind === 'ioc') {
          state.iocFindings.push(data);
        }
        break;

      case 'done':
        state.doneData = data;
        state.globalScore = clampScore(data.globalScore);
        if (data.scores) state.scores = normalizeScores(data.scores);
        state.progressDone = true;
        updateProgress();
        break;

      case 'final_report':
        if (data.report && typeof data.report === 'object') {
          state.finalReport = data.report;
          syncFromFinalReport(data.report);
        }
        break;

      case 'process_exit':
        state.running = false;
        state.pendingStart = false;
        state.exitData = data;
        if (state.elapsedTimer) clearInterval(state.elapsedTimer);
        state.elapsedTimer = null;
        const dot = document.getElementById('console-dot');
        if (dot) dot.style.background = '#6b7280';
        updateConnectionUI();
        showResults();
        break;

      case 'stopping':
        addLog({ level: 'WARN', message: data.message || 'Arrêt en cours…', timestamp: now() });
        setText('current-step', 'Arrêt de PowerShell en cours…');
        updateConnectionUI();
        break;

      case 'error':
        const wasPending = state.pendingStart;
        state.pendingStart = false;
        addLog({ level: 'ERROR', message: data.message, timestamp: now() });
        if (wasPending && !state.running) showScreen('launcher');
        updateConnectionUI();
        break;
    }
  }

  // ============================================================
  // PROFILES
  // ============================================================
  function loadProfiles() {
    apiFetch('/api/profiles')
      .then(profiles => {
        const grid = document.getElementById('profiles-grid');
        grid.replaceChildren();
        for (const profile of Array.isArray(profiles) ? profiles : []) {
          if (!profile || !['Full', 'Quick', 'Security', 'Gaming', 'DryRun', 'Custom'].includes(profile.id)) continue;
          const card = document.createElement('button');
          card.type = 'button';
          card.className = 'card card-glow profile-card';
          card.dataset.profile = profile.id;
          card.style.setProperty('--profile-color', safeColor(profile.color));
          card.setAttribute('aria-pressed', 'false');
          card.addEventListener('click', () => window.selectProfile(profile.id));

          appendTextElement(card, 'span', 'profile-icon', profile.icon);
          appendTextElement(card, 'div', 'profile-name', profile.name);
          appendTextElement(card, 'div', 'profile-desc', profile.description);
          appendTextElement(card, 'div', 'profile-details', profile.details);
          appendTextElement(card, 'span', 'profile-estimate', `⏱ ${profile.estimate || '—'}`);
          grid.appendChild(card);
        }
      })
      .catch(() => {
        const error = document.createElement('div');
        error.className = 'card load-error';
        error.textContent = '❌ Impossible de charger les profils. Vérifiez le jeton et le serveur.';
        document.getElementById('profiles-grid').replaceChildren(error);
      });
  }

  window.selectProfile = function(id) {
    state.selectedProfile = id;
    
    // Update cards UI
    document.querySelectorAll('.profile-card').forEach(c => {
      const selected = c.dataset.profile === id;
      c.classList.toggle('selected', selected);
      c.setAttribute('aria-pressed', String(selected));
    });

    // Show/hide profile-specific controls
    const panel = document.getElementById('custom-panel');
    if (id === 'Custom') {
      panel.classList.add('open');
    } else {
      panel.classList.remove('open');
    }
    const gamingPanel = document.getElementById('gaming-panel');
    if (gamingPanel) gamingPanel.hidden = id !== 'Gaming';

    // Enable launch button
    const btn = document.getElementById('btn-launch');
    btn.disabled = !state.connected || state.running || state.pendingStart;
    if (id === 'Gaming') updateGamingControls();
    else setText('launch-text', `Lancer ${id === 'DryRun' ? 'Dry Run' : id}`);
  };

  // ============================================================
  // CUSTOM OPTIONS
  // ============================================================
  function buildCustomOptions() {
    const grid = document.getElementById('options-grid');
    grid.replaceChildren();
    for (const option of CUSTOM_OPTIONS) {
      const label = document.createElement('label');
      label.className = 'option-toggle';
      const toggle = document.createElement('span');
      toggle.className = 'toggle-switch';
      const input = document.createElement('input');
      input.type = 'checkbox';
      input.id = `opt-${option.id}`;
      input.checked = option.default;
      const track = document.createElement('span');
      track.className = 'toggle-track';
      track.setAttribute('aria-hidden', 'true');
      toggle.append(input, track);
      const text = document.createElement('span');
      text.className = 'option-label';
      text.textContent = option.label;
      label.append(toggle, text);
      grid.appendChild(label);
    }
  }

  function getOptions() {
    const opts = {};
    CUSTOM_OPTIONS.forEach(opt => {
      const el = document.getElementById('opt-' + opt.id);
      if (el) opts[opt.id] = el.checked;
    });
    return opts;
  }

  // ============================================================
  // GAMING OPTIONS
  // ============================================================
  function setupGamingControls() {
    document.querySelectorAll('input[name="gaming-mode"]').forEach(input => {
      input.addEventListener('change', updateGamingControls);
    });
    updateGamingControls();
  }

  function getGamingMode() {
    const selected = document.querySelector('input[name="gaming-mode"]:checked');
    return normalizeGamingMode(selected?.value);
  }

  function updateGamingControls() {
    const mode = getGamingMode();
    const help = {
      Audit: 'Audit en lecture seule : aucun paramètre système n’est modifié.',
      Enable: 'Optimisation réversible : active Game Mode, désactive la capture Game DVR et utilise High Performance uniquement sur un desktop identifié.',
      Restore: 'Restauration : Sentinel utilise automatiquement la dernière sauvegarde Gaming disponible.'
    };
    const launchLabel = {
      Audit: 'Auditer Gaming',
      Enable: 'Optimiser Gaming',
      Restore: 'Restaurer Gaming'
    };
    setText('gaming-mode-help', help[mode]);
    if (state.selectedProfile === 'Gaming') setText('launch-text', launchLabel[mode]);
  }

  function confirmGamingAction(mode) {
    if (mode === 'Audit') return true;
    if (mode === 'Enable') {
      return window.confirm(
        'Activer les optimisations Gaming réversibles ?\n\n' +
        'Game Mode sera activé et Game DVR/enregistrement en arrière-plan sera désactivé. Le plan High Performance ne sera appliqué que sur un desktop identifié.\n\n' +
        'Sentinel crée une sauvegarde avant toute modification. Defender, VBS, HAGS et les services Xbox ne sont pas modifiés.\n\n' +
        'Continuer ?'
      );
    }
    return window.confirm(
      'Restaurer la dernière sauvegarde Gaming ?\n\n' +
      'Les paramètres enregistrés lors de la dernière optimisation seront réappliqués. Defender, VBS, HAGS et les services Xbox ne sont pas modifiés.\n\n' +
      'Continuer ?'
    );
  }

  // ============================================================
  // LAUNCH
  // ============================================================
  document.addEventListener('DOMContentLoaded', () => {
    document.getElementById('btn-launch').addEventListener('click', () => {
      if (!state.selectedProfile || !state.connected || state.running || state.pendingStart) return;

      const profile = state.selectedProfile;
      let options = profile === 'Custom' ? getOptions() : {};
      if (profile === 'Gaming') {
        const gamingMode = getGamingMode();
        if (!confirmGamingAction(gamingMode)) return;
        options = { gamingMode };
      }
      
      // Reset execution state
      resetState();
      state.activeProfile = profile;
      state.gamingMode = profile === 'Gaming' ? options.gamingMode : null;
      state.options = options;
      state.runId = null;
      state.lastSeq = 0;
      state.pendingStart = true;
      sessionStorage.removeItem('sentinelRunId');
      
      // Clear UI
      document.getElementById('steps-grid').innerHTML = '';
      document.getElementById('console-body').innerHTML = '';
      updateCountersUI();
      updateProgress();
      
      const sent = wsSend({
        type: 'start',
        profile,
        options: options
      });
      if (sent) {
        showScreen('running');
        setText('running-title', 'Démarrage de la maintenance…');
        setText('running-profile', `Profil demandé: ${formatRunProfile(profile, state.gamingMode)}`);
        setText('current-step', 'En attente de PowerShell…');
      } else {
        state.pendingStart = false;
        showScreen('launcher');
      }
      updateConnectionUI();
    });
  });

  // ============================================================
  // STOP
  // ============================================================
  window.stopMaintenance = function() {
    if (confirm('Arrêter la maintenance en cours ?')) {
      wsSend({ type: 'stop', runId: state.runId });
    }
  };

  // ============================================================
  // EXECUTION UPDATES
  // ============================================================
  function addLog(data) {
    const entry = {
      level: normalizeStatus(data.level, 'INFO'),
      message: String(data.message || '').slice(0, 262144),
      timestamp: String(data.timestamp || now()).slice(0, 64)
    };
    state.logs.push(entry);
    if (state.logs.length > 500) state.logs.shift();
    const body = document.getElementById('console-body');
    if (!body) return;
    
    const div = document.createElement('div');
    div.className = `log-line log-${entry.level}`;
    
    div.textContent = `[${entry.timestamp}] ${entry.message}`;
    body.appendChild(div);
    
    // Auto-scroll
    body.scrollTop = body.scrollHeight;
    
    // Keep max 500 lines
    while (body.children.length > 500) {
      body.removeChild(body.firstChild);
    }
  }

  function addStep(data) {
    const index = finiteInteger(data.index, state.steps.length);
    const existing = state.steps.find(s => s.index === index);
    if (existing) return;
    
    state.steps.push({
      name: String(data.name || 'Étape sans nom'),
      category: String(data.category || ''),
      status: 'running',
      duration: null,
      index
    });

    const grid = document.getElementById('steps-grid');
    const el = document.createElement('div');
    el.className = 'step-item';
    el.id = `step-${index}`;
    el.innerHTML = `
      <div class="step-icon running">⟳</div>
      <div class="step-info">
        <div class="step-name">${escapeHtml(data.name)}</div>
        <div class="step-category">${escapeHtml(data.category)}</div>
      </div>
      <div class="step-duration">...</div>
    `;
    grid.appendChild(el);
  }

  function updateStep(data) {
    const index = finiteInteger(data.index, -1);
    const el = document.getElementById(`step-${index}`);
    if (!el) return;

    const step = state.steps.find(s => s.index === index);
    if (step) {
      step.status = data.status;
      step.duration = data.duration;
    }

    const icon = el.querySelector('.step-icon');
    const dur = el.querySelector('.step-duration');

    if (data.status === 'Done') {
      icon.className = 'step-icon done';
      icon.textContent = '✓';
    } else if (data.status === 'Failed') {
      icon.className = 'step-icon failed';
      icon.textContent = '✕';
    }

    if (data.duration != null) {
      dur.textContent = formatDuration(data.duration);
    }
  }

  function addResult(data) {
    const result = normalizeResult(data);
    const existingIndex = state.results.findIndex(item => item.key === result.key);
    if (existingIndex === -1) state.results.push(result);
    else state.results[existingIndex] = result;
    recalculateCounters();
    updateCountersUI();
  }

  function recalculateCounters() {
    state.counters = { ok: 0, warn: 0, err: 0, skip: 0, info: 0 };
    for (const result of state.results) {
      const status = normalizeStatus(result.status);
      if (status === 'OK') state.counters.ok++;
      else if (status === 'WARN') state.counters.warn++;
      else if (status === 'ERROR') state.counters.err++;
      else if (status === 'SKIP') state.counters.skip++;
      else state.counters.info++;
    }
  }

  function updateCountersUI() {
    setText('count-ok', state.counters.ok);
    setText('count-warn', state.counters.warn);
    setText('count-err', state.counters.err);
    setText('count-skip', state.counters.skip);
  }

  function updateProgress() {
    const completed = Math.max(0, finiteInteger(state.progress?.completed, 0));
    const total = Math.max(0, finiteInteger(state.progress?.total, 0));
    const section = Math.max(0, finiteInteger(state.sections.current, 0));
    const sectionTotal = Math.max(0, finiteInteger(state.sections.total, 0));
    let pct = 0;

    // PowerShell emits the precomputed total and completed count. Sections are a
    // fallback for older scripts that did not expose a stable step denominator.
    if (state.progressDone) pct = 100;
    else if (total > 0) pct = Math.floor((Math.min(completed, total) / total) * 100);
    else if (sectionTotal > 0 && section > 0) pct = Math.floor(((section - 1) / sectionTotal) * 100);
    if (state.running) pct = Math.min(pct, 99);
    pct = Math.min(Math.max(pct, 0), 100);

    // Update circular progress
    const circle = document.getElementById('progress-fill');
    if (circle) {
      const circumference = 2 * Math.PI * 65; // r=65
      circle.style.strokeDasharray = circumference;
      circle.style.strokeDashoffset = circumference - (pct / 100) * circumference;
    }

    setText('progress-pct', pct + '%');
    const progressCard = document.getElementById('progress-card');
    if (progressCard) {
      progressCard.setAttribute('aria-valuenow', String(pct));
      progressCard.setAttribute('aria-valuetext', `${pct} %, ${completed} étape(s) terminée(s)`);
    }
    
    const bar = document.getElementById('progress-bar');
    if (bar) bar.style.width = pct + '%';
  }

  function startElapsedTimer() {
    if (state.elapsedTimer) clearInterval(state.elapsedTimer);
    state.elapsedTimer = setInterval(() => {
      if (!state.startTime) return;
      const elapsed = Math.floor((Date.now() - state.startTime) / 1000);
      const min = Math.floor(elapsed / 60);
      const sec = elapsed % 60;
      const el = document.getElementById('running-title');
      if (el) el.textContent = `Maintenance en cours... ${min}m ${sec.toString().padStart(2, '0')}s`;
    }, 1000);
  }

  window.toggleConsole = function() {
    const body = document.getElementById('console-body');
    const hidden = body.style.display === 'none';
    body.style.display = hidden ? 'block' : 'none';
    const button = document.getElementById('btn-toggle-console');
    if (button) button.setAttribute('aria-expanded', String(hidden));
  };

  // ============================================================
  // RESULTS SCREEN
  // ============================================================
  function showResults() {
    showScreen('results');
    
    const report = state.finalReport;
    const done = state.doneData;
    const exit = state.exitData || {};
    const reportScore = reportValue(report, 'globalScore', 'GlobalScore');
    const globalScore = (exit.success || exit.partial) && done && report
      ? nullableScore(reportScore ?? done.globalScore)
      : null;
    const scores = globalScore === null ? null : normalizeScores(reportValue(report, 'scores', 'Scores') || done.scores);

    const resultTitle = document.querySelector('#screen-results .header .title');
    const outcome = document.getElementById('run-outcome');
    if (exit.success) {
      resultTitle.textContent = 'Maintenance terminée';
      if (outcome) outcome.textContent = 'Exécution complète et rapport vérifié.';
    } else if (exit.status === 'timedout') {
      resultTitle.textContent = 'Délai maximal atteint';
      if (outcome) outcome.textContent = exit.message || 'La maintenance a été interrompue par son timeout global.';
    } else if (exit.partial) {
      resultTitle.textContent = 'Maintenance partielle';
      if (outcome) outcome.textContent = exit.message || 'Certaines opérations n’ont pas pu être terminées.';
    } else if (exit.status === 'stopped') {
      resultTitle.textContent = 'Maintenance arrêtée';
      if (outcome) outcome.textContent = exit.message || 'Arrêt demandé par l’utilisateur.';
    } else {
      resultTitle.textContent = 'Échec de la maintenance';
      if (outcome) outcome.textContent = exit.message || 'Aucun résultat final fiable n’est disponible.';
    }
    if (outcome) outcome.className = `run-outcome outcome-${safeOutcome(exit.status)}`;

    // Duration
    let durationStr = '—';
    if (done && done.durationStr) {
      durationStr = done.durationStr;
    } else if (state.startTime) {
      const secs = Math.floor((Date.now() - state.startTime) / 1000);
      durationStr = formatDuration(secs);
    }

    document.getElementById('results-subtitle').textContent =
      `Durée: ${durationStr} · ${state.results.length} opérations · ${state.findings.length} findings`;

    // Animate score gauge
    renderGauge(globalScore);
    
    // Sub-scores
    renderSubScores(scores);
    
    // System meta
    renderMeta(done, report);
    
    // Findings
    renderFindings();
    
    // IOC
    renderIOC();
    
    // Timeline
    renderTimeline();
    
    // Results table
    renderResultsTable();

    // Auto-fix button logic
    const autofixBtn = document.getElementById('btn-autofix');
    if (autofixBtn) {
      const actionableFinding = state.findings.some(isAutoFixableFinding);
      if ((exit.success || exit.partial) && state.activeProfile !== 'Gaming' && actionableFinding) {
        autofixBtn.style.display = 'inline-block';
      } else {
        autofixBtn.style.display = 'none';
      }
    }
  }

  window.runAutoFix = function() {
    if (!state.connected || state.running || state.pendingStart) return;
    resetState();
    state.activeProfile = 'Security';
    state.runId = null;
    state.lastSeq = 0;
    state.pendingStart = true;
    sessionStorage.removeItem('sentinelRunId');
    document.getElementById('steps-grid').innerHTML = '';
    document.getElementById('console-body').innerHTML = '';
    updateCountersUI();
    updateProgress();
    
    const sent = wsSend({
      type: 'start',
      profile: 'Security',
      options: { autoFix: true }
    });
    if (sent) {
      showScreen('running');
      document.getElementById('running-profile').textContent = 'Profil demandé: Auto-Fix (Security)';
      setText('running-title', 'Démarrage de l’Auto-Fix…');
    } else {
      state.pendingStart = false;
      showScreen('results');
    }
    updateConnectionUI();
  };

  function renderGauge(score) {
    const fill = document.getElementById('gauge-fill');
    const numEl = document.getElementById('gauge-number');
    const statusEl = document.getElementById('gauge-status');
    
    if (score === null) {
      numEl.textContent = '—';
      numEl.style.color = 'var(--text-mute)';
      statusEl.textContent = 'INDISPONIBLE';
      statusEl.style.color = 'var(--text-mute)';
      fill.style.strokeDashoffset = 2 * Math.PI * 80;
      return;
    }
    score = clampScore(score);
    const color = scoreColor(score);
    const label = scoreLabel(score);
    
    // Animate the score number
    animateNumber(numEl, 0, score, 1500);
    
    statusEl.textContent = label;
    statusEl.style.color = color;
    numEl.style.color = color;
    
    // Animate circle
    const circumference = 2 * Math.PI * 80;
    fill.style.stroke = color;
    fill.style.strokeDasharray = circumference;
    
    // Delay for visual effect
    setTimeout(() => {
      fill.style.strokeDashoffset = circumference - (score / 100) * circumference;
    }, 100);
  }

  function renderSubScores(scores) {
    const container = document.getElementById('sub-scores');
    const items = [
      { key: 'Security',    icon: '🛡️', label: 'Sécurité' },
      { key: 'Performance', icon: '⚡', label: 'Performance' },
      { key: 'Reliability', icon: '🔧', label: 'Fiabilité' },
      { key: 'Storage',     icon: '💾', label: 'Stockage' }
    ];

    container.innerHTML = items.map(item => {
      const available = scores !== null;
      const val = available ? clampScore(scores[item.key]) : 0;
      const color = scoreColor(val);
      return `
        <div class="card sub-score-card" style="--score-color: ${color}">
          <div class="sub-score-label">${item.icon} ${item.label}</div>
          <div class="sub-score-value">${available ? val : '—'}</div>
          <div class="sub-score-bar">
            <div class="sub-score-bar-fill" style="width: ${val}%; background: ${color}"></div>
          </div>
        </div>
      `;
    }).join('');
  }

  function renderMeta(done, report) {
    const grid = document.getElementById('meta-grid');
    const r = report || {};
    
    const items = [];
    const computer = reportValue(r, 'computer', 'Computer');
    const user = reportValue(r, 'user', 'User');
    if (computer) items.push({ key: 'Machine', value: computer });
    if (user) items.push({ key: 'Utilisateur', value: user });
    
    // Add duration
    let dur = '—';
    if (done && done.durationStr) dur = done.durationStr;
    else if (reportValue(r, 'duration', 'Duration') != null) dur = formatDuration(reportValue(r, 'duration', 'Duration'));
    items.push({ key: 'Durée', value: dur });
    
    // Summary counts
    items.push({ key: 'Résultats', value: `${state.counters.ok} OK / ${state.counters.warn} Warn / ${state.counters.err} Err` });
    items.push({ key: 'Findings', value: `${state.findings.length} sécurité` });
    items.push({ key: 'IOC', value: `${state.iocFindings.length} indicateur(s)` });

    if (done) {
      if (done.logFile) items.push({ key: 'Log', value: shortPath(done.logFile) });
      if (done.reportFile) items.push({ key: 'Rapport HTML', value: shortPath(done.reportFile) });
    }

    grid.innerHTML = items.map(i => `
      <div class="card meta-item">
        <div class="meta-key">${i.key}</div>
        <div class="meta-value">${escapeHtml(i.value)}</div>
      </div>
    `).join('');
  }

  function renderFindings() {
    const section = document.getElementById('findings-section');
    const list = document.getElementById('findings-list');
    const title = document.getElementById('findings-title');
    
    // Merge from report if we have it
    const findings = state.findings.filter(item => item && typeof item === 'object');
    
    if (findings.length === 0) {
      section.style.display = 'none';
      return;
    }
    
    section.style.display = 'block';
    title.textContent = `🛡️ Findings sécurité (${findings.length})`;
    
    // Sort by severity
    const sevOrder = { critical: 0, high: 1, medium: 2, low: 3, info: 4 };
    findings.sort((a, b) => {
      const left = String(a.severity || a.Severity || '').toLowerCase();
      const right = String(b.severity || b.Severity || '').toLowerCase();
      return (sevOrder[left] ?? 5) - (sevOrder[right] ?? 5);
    });
    
    list.innerHTML = findings.map(f => {
      const sev = safeSeverity(f.severity || f.Severity);
      const title = f.title || f.Title || '';
      const detail = f.detail || f.Detail || '';
      const cat = f.category || f.Category || '';
      return `
        <div class="finding-item sev-${sev}">
          <div style="display:flex;align-items:center;gap:0.5rem;flex-wrap:wrap">
            <span class="sev-badge badge-${sev}">${sev}</span>
            ${cat ? `<span class="finding-category">${escapeHtml(cat)}</span>` : ''}
            <span class="finding-title">${escapeHtml(title)}</span>
          </div>
          ${detail ? `<div class="finding-detail">${escapeHtml(detail)}</div>` : ''}
        </div>
      `;
    }).join('');
  }

  function renderIOC() {
    const section = document.getElementById('ioc-section');
    const tbody = document.querySelector('#ioc-table tbody');
    const title = document.getElementById('ioc-title');
    
    const iocs = state.iocFindings.filter(item => item && typeof item === 'object');
    
    if (iocs.length === 0) {
      section.style.display = 'none';
      return;
    }
    
    section.style.display = 'block';
    title.textContent = `🚨 Indicateurs de compromission (${iocs.length})`;
    
    tbody.innerHTML = iocs.map(i => {
      const sev = safeSeverity(i.severity || i.Severity, 'medium');
      return `<tr>
        <td><span class="sev-badge badge-${sev}">${sev}</span></td>
        <td>${escapeHtml(i.iocType || i.Type || '')}</td>
        <td><code>${escapeHtml(i.indicator || i.Indicator || '')}</code></td>
        <td style="font-size:0.78rem;color:var(--text-dim)">${escapeHtml(i.detail || i.Detail || '')}</td>
      </tr>`;
    }).join('');
  }

  function renderTimeline() {
    const container = document.getElementById('timeline-items');
    
    let timeline = state.steps;
    const reportTimeline = reportValue(state.finalReport, 'timeline', 'Timeline');
    if (Array.isArray(reportTimeline) && reportTimeline.length > 0) {
      timeline = reportTimeline.filter(item => item && typeof item === 'object');
    }
    
    if (timeline.length === 0) {
      container.innerHTML = '<div style="padding:1rem;color:var(--text-mute);text-align:center">Aucune donnée de timeline</div>';
      return;
    }

    const totalDur = timeline.reduce((sum, t) => sum + finiteNumber(t.duration ?? t.Duration, 0), 0) || 1;
    
    container.innerHTML = timeline.map(t => {
      const name = t.name || t.Name || '—';
      const cat = t.category || t.Category || '';
      const dur = finiteNumber(t.duration ?? t.Duration, 0);
      const status = t.status || t.Status || 'Done';
      const pct = Math.min(100, Math.max(2, (finiteNumber(dur, 0) / totalDur) * 100));
      const cls = status === 'Done' ? 'tl-done' : (status === 'Failed' ? 'tl-failed' : 'tl-done');
      
      return `
        <div class="tl-item">
          <div class="tl-name">${escapeHtml(name)}</div>
          <div class="tl-cat">${escapeHtml(cat)}</div>
          <div class="tl-bar"><div class="tl-fill ${cls}" style="width:${pct}%"></div></div>
          <div class="tl-dur">${formatDuration(dur)}</div>
        </div>
      `;
    }).join('');
  }

  function renderResultsTable() {
    const tbody = document.querySelector('#results-table tbody');
    const titleEl = document.getElementById('results-table-title');
    
    const results = state.results;
    
    titleEl.textContent = `📋 Résultats détaillés (${results.length})`;
    
    tbody.innerHTML = results.map(r => {
      const status = normalizeStatus(r.status);
      const cls = statusClass(status);
      return `<tr data-status="${status}">
        <td>${escapeHtml(r.key)}</td>
        <td class="${cls}">${escapeHtml(r.message || `${r.icon || ''} ${status}`)}</td>
      </tr>`;
    }).join('');
  }

  // ============================================================
  // FILTERS & SEARCH
  // ============================================================
  function setupFilters() {
    document.addEventListener('click', (e) => {
      const btn = e.target.closest('.filter-btn');
      if (!btn) return;
      
      const parent = btn.parentElement;
      parent.querySelectorAll('.filter-btn').forEach(b => b.classList.remove('active'));
      btn.classList.add('active');
      
      applyFilter(btn.dataset.filter);
    });

    document.addEventListener('input', (e) => {
      if (e.target.id === 'results-search') {
        applyFilter();
      }
    });
  }

  function applyFilter(statusFilter) {
    const activeBtn = document.querySelector('.filter-btn.active');
    const filter = statusFilter || (activeBtn ? activeBtn.dataset.filter : 'all');
    const search = (document.getElementById('results-search')?.value || '').toLowerCase();
    
    document.querySelectorAll('#results-table tbody tr').forEach(row => {
      const matchFilter = filter === 'all' || row.dataset.status === filter;
      const matchSearch = !search || row.textContent.toLowerCase().includes(search);
      row.style.display = (matchFilter && matchSearch) ? '' : 'none';
    });
  }

  // ============================================================
  // LAST RUN INFO
  // ============================================================
  function loadLastRun() {
    apiFetch('/api/history')
      .then(history => {
        if (!history || history.length === 0) return;
        const last = [...history].reverse().find(item => item && typeof item === 'object');
        if (!last) return;
        const date = last.Timestamp ? new Date(last.Timestamp).toLocaleString('fr-FR') : '—';
        const lastScores = normalizeScores(last.Scores || last.scores);
        const score = Math.round(
          (lastScores.Security * 0.35) +
          (lastScores.Performance * 0.20) +
          (lastScores.Reliability * 0.25) +
          (lastScores.Storage * 0.20)
        );
        const color = scoreColor(score);

        const container = document.getElementById('last-run-info');
        container.replaceChildren(document.createTextNode(`Dernière exécution: ${date} `));
        const pill = document.createElement('span');
        pill.className = 'score-pill';
        pill.style.background = `${color}22`;
        pill.style.color = color;
        pill.textContent = `Score: ${score}/100`;
        container.append(
          pill,
          document.createTextNode(` · ${finiteInteger(last.SecurityCount ?? last.securityCount, 0)} findings · ${finiteInteger(last.Warnings ?? last.warnings, 0)} warnings`)
        );
      })
      .catch(() => {});
  }

  // ============================================================
  // EXPORT & ACTIONS
  // ============================================================
  window.exportResults = function() {
    const data = state.finalReport || {
      results: state.results,
      findings: state.findings,
      iocFindings: state.iocFindings,
      scores: state.scores,
      globalScore: state.globalScore,
      steps: state.steps
    };
    
    const blob = new Blob([JSON.stringify(data, null, 2)], { type: 'application/json' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = `sentinel-report-${new Date().toISOString().replace(/[:.]/g, '-')}.json`;
    a.click();
    URL.revokeObjectURL(url);
  };

  window.copyFindings = function() {
    const findings = state.findings.map(f => {
      const sev = f.severity || f.Severity || '';
      const title = f.title || f.Title || '';
      const detail = f.detail || f.Detail || '';
      return `[${sev}] ${title}${detail ? ' — ' + detail : ''}`;
    }).join('\n');
    
    navigator.clipboard.writeText(findings || '(aucun finding)')
      .then(() => alert(`${state.findings.length} finding(s) copiés`))
      .catch(() => {});
  };

  // ============================================================
  // UTILITIES
  // ============================================================
  function bindStaticActions() {
    const bindings = [
      ['btn-demo', () => window.runDemo()],
      ['btn-toggle-console', () => window.toggleConsole()],
      ['btn-stop', () => window.stopMaintenance()],
      ['btn-autofix', () => window.runAutoFix()],
      ['btn-new-run', () => window.goToLauncher()],
      ['btn-export', () => window.exportResults()],
      ['btn-copy-findings', () => window.copyFindings()]
    ];
    for (const [id, handler] of bindings) {
      const element = document.getElementById(id);
      if (element) element.addEventListener('click', handler);
    }
  }

  function syncFromFinalReport(report) {
    const reportResults = reportValue(report, 'results', 'Results');
    state.results = normalizeResults(reportResults);
    const findings = reportValue(report, 'securityFindings', 'SecurityFindings');
    const iocs = reportValue(report, 'iocFindings', 'IOCFindings');
    state.findings = Array.isArray(findings) ? findings.filter(item => item && typeof item === 'object') : [];
    state.iocFindings = Array.isArray(iocs) ? iocs.filter(item => item && typeof item === 'object') : [];
    state.scores = normalizeScores(reportValue(report, 'scores', 'Scores'));
    state.globalScore = nullableScore(reportValue(report, 'globalScore', 'GlobalScore'));
    recalculateCounters();
    updateCountersUI();
  }

  function normalizeResults(results) {
    if (Array.isArray(results)) return results.map(normalizeResult);
    if (!results || typeof results !== 'object') return [];
    return Object.entries(results).map(([key, value]) => normalizeResult({ key, ...(value && typeof value === 'object' ? value : {}) }));
  }

  function normalizeResult(result) {
    const value = result && typeof result === 'object' ? result : {};
    return {
      key: String(value.key ?? value.Key ?? 'Résultat sans nom').slice(0, 512),
      status: normalizeStatus(value.status ?? value.Status),
      message: String(value.message ?? value.Message ?? '').slice(0, 262144),
      icon: String(value.icon ?? value.Icon ?? '').slice(0, 16)
    };
  }

  function normalizeScores(scores) {
    const source = scores && typeof scores === 'object' ? scores : {};
    return {
      Security: clampScore(source.Security ?? source.security),
      Performance: clampScore(source.Performance ?? source.performance),
      Reliability: clampScore(source.Reliability ?? source.reliability),
      Storage: clampScore(source.Storage ?? source.storage)
    };
  }

  function reportValue(report, ...keys) {
    if (!report || typeof report !== 'object') return undefined;
    for (const key of keys) {
      if (Object.prototype.hasOwnProperty.call(report, key)) return report[key];
    }
    return undefined;
  }

  function finiteNumber(value, fallback = 0) {
    const number = Number(value);
    return Number.isFinite(number) ? number : fallback;
  }

  function finiteInteger(value, fallback = 0) {
    const number = Number(value);
    return Number.isSafeInteger(number) ? number : fallback;
  }

  function nullableScore(value) {
    const number = Number(value);
    return Number.isFinite(number) ? Math.min(100, Math.max(0, Math.round(number))) : null;
  }

  function clampScore(value) {
    return nullableScore(value) ?? 0;
  }

  function normalizeStatus(value, fallback = 'INFO') {
    const status = String(value || '').toUpperCase();
    return ['OK', 'WARN', 'ERROR', 'INFO', 'SKIP', 'TITLE', 'STEP', 'DEBUG'].includes(status) ? status : fallback;
  }

  function normalizeProfile(value) {
    const profile = String(value || '');
    return ['Full', 'Quick', 'Security', 'Gaming', 'DryRun', 'Custom', 'Demo'].includes(profile) ? profile : '—';
  }

  function normalizeGamingMode(value) {
    const mode = String(value || 'Audit');
    return ['Audit', 'Enable', 'Restore'].includes(mode) ? mode : 'Audit';
  }

  function formatRunProfile(profile, gamingMode) {
    const safeProfile = normalizeProfile(profile);
    if (safeProfile !== 'Gaming') return safeProfile;
    const labels = { Audit: 'Audit', Enable: 'Optimisation', Restore: 'Restauration' };
    const safeMode = normalizeGamingMode(gamingMode);
    return `Gaming · ${labels[safeMode]}`;
  }

  function safeSeverity(value, fallback = 'info') {
    const severity = String(value || fallback).toLowerCase();
    return ['critical', 'high', 'medium', 'low', 'info'].includes(severity) ? severity : fallback;
  }

  function isAutoFixableFinding(finding) {
    if (!finding || typeof finding !== 'object') return false;
    if (safeSeverity(finding.severity || finding.Severity) === 'info') return false;
    const title = String(finding.title || finding.Title || '');
    return /^(Firewall désactivé|Defender temps-réel désactivé|Signatures Defender obsolètes|Behavior Monitor désactivé|RDP actif sans NLA|CIS: (SMBv1 désactivé|UAC activé|Network Level Authentication RDP|Autorun USB désactivé|LLMNR désactivé))$/i.test(title);
  }

  function safeOutcome(value) {
    const outcome = String(value || 'failed').toLowerCase();
    return ['success', 'partial', 'timedout', 'stopped', 'failed'].includes(outcome) ? outcome : 'failed';
  }

  function safeColor(value) {
    return /^#[0-9a-f]{6}$/i.test(String(value || '')) ? value : '#60a5fa';
  }

  function appendTextElement(parent, tagName, className, value) {
    const element = document.createElement(tagName);
    element.className = className;
    element.textContent = String(value ?? '');
    parent.appendChild(element);
    return element;
  }

  function scoreColor(score) {
    if (score >= 85) return '#00d4aa';
    if (score >= 65) return '#f59e0b';
    if (score >= 40) return '#fb7185';
    return '#ef4444';
  }

  function scoreLabel(score) {
    if (score >= 85) return 'EXCELLENT';
    if (score >= 65) return 'BON';
    if (score >= 40) return 'À SURVEILLER';
    return 'CRITIQUE';
  }

  function statusClass(status) {
    switch ((status || '').toUpperCase()) {
      case 'OK':    return 'status-ok';
      case 'WARN':  return 'status-warn';
      case 'ERROR': return 'status-err';
      case 'INFO':  return 'status-info';
      case 'SKIP':  return 'status-skip';
      default:      return '';
    }
  }

  function formatDuration(seconds) {
    if (!seconds && seconds !== 0) return '—';
    if (seconds < 1) return '<1s';
    if (seconds < 60) return Math.round(seconds) + 's';
    const min = Math.floor(seconds / 60);
    const sec = Math.round(seconds % 60);
    if (seconds < 3600) return `${min}m ${sec}s`;
    const hr = Math.floor(seconds / 3600);
    return `${hr}h ${Math.floor((seconds % 3600) / 60)}m`;
  }

  function shortPath(p) {
    if (!p) return '—';
    const parts = String(p).split('\\');
    return parts.length > 2 ? '..\\' + parts.slice(-2).join('\\') : p;
  }

  function escapeHtml(str) {
    if (str === null || str === undefined) return '';
    return String(str)
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;');
  }

  function setText(id, text) {
    const el = document.getElementById(id);
    if (el) el.textContent = text;
  }

  function now() {
    return new Date().toLocaleTimeString('fr-FR');
  }

  function animateNumber(el, from, to, duration) {
    const start = performance.now();
    function update(time) {
      const progress = Math.min((time - start) / duration, 1);
      const eased = 1 - Math.pow(1 - progress, 3); // ease-out cubic
      const current = Math.round(from + (to - from) * eased);
      el.textContent = current;
      if (progress < 1) requestAnimationFrame(update);
    }
    requestAnimationFrame(update);
  }

  function updateFooterTime() {
    const el = document.getElementById('footer-time');
    if (el) el.textContent = new Date().toLocaleString('fr-FR');
  }

  // ============================================================
  // DEMO MODE — Simulate maintenance for UI testing
  // ============================================================
  window.runDemo = function() {
    resetState();
    state.running = true;
    state.activeProfile = 'Demo';
    state.startTime = Date.now();

    document.getElementById('steps-grid').innerHTML = '';
    document.getElementById('console-body').innerHTML = '';
    updateCountersUI();
    updateProgress();

    showScreen('running');
    document.getElementById('running-profile').textContent = 'Profil: Demo';
    startElapsedTimer();

    const demoSections = [
      { name: 'Rotation des logs', steps: [
        { name: 'Rotation logs', cat: 'Logs', dur: 0.3, status: 'OK', msg: '✅ Rien à purger' }
      ]},
      { name: 'Intégrité système', steps: [
        { name: 'DISM CheckHealth', cat: 'Integrity', dur: 4.2, status: 'OK', msg: '✅ Intègre' },
        { name: 'SFC Scan', cat: 'Integrity', dur: 12.8, status: 'OK', msg: '✅ Aucune violation' },
        { name: 'Pending Reboot', cat: 'Integrity', dur: 0.5, status: 'OK', msg: '✅ Aucun reboot requis' }
      ]},
      { name: 'Santé matérielle', steps: [
        { name: 'SMART disks', cat: 'Hardware', dur: 1.8, status: 'OK', msg: '✅ 2 disque(s) sains' },
        { name: 'Battery', cat: 'Hardware', dur: 2.1, status: 'SKIP', msg: '⏭️ Machine fixe' },
        { name: 'Event Log audit', cat: 'Reliability', dur: 3.2, status: 'WARN', msg: '⚠️ 8 events Error/Critical' }
      ]},
      { name: 'Audit Sécurité', steps: [
        { name: 'Firewall', cat: 'Security', dur: 0.8, status: 'OK', msg: '✅ Tous profils actifs' },
        { name: 'Defender', cat: 'Security', dur: 1.5, status: 'OK', msg: '✅ Actif, signatures 1j' },
        { name: 'Local admins', cat: 'Security', dur: 0.6, status: 'OK', msg: '✅ 2 membre(s)' },
        { name: 'Scheduled tasks', cat: 'Security', dur: 2.4, status: 'WARN', msg: '⚠️ 1 tâche(s) suspecte(s)', finding: { title: 'Tâche planifiée suspecte: UpdateCheck', severity: 'High', detail: 'powershell -enc ...', category: 'Persistence' }},
        { name: 'IOC Detection', cat: 'Security', dur: 3.1, status: 'OK', msg: '✅ Aucun indicateur suspect' },
        { name: 'Mini-CIS Benchmark', cat: 'Security', dur: 4.5, status: 'WARN', msg: '⚠️ 11/15 checks (73%)', finding: { title: 'CIS: SMBv1 actif', severity: 'Medium', detail: 'SMBv1 vulnérable (EternalBlue)', category: 'Hardening' }}
      ]},
      { name: 'Performance', steps: [
        { name: 'Power plan', cat: 'Performance', dur: 0.3, status: 'OK', msg: '✅ High performance' },
        { name: 'Startup analyzer', cat: 'Performance', dur: 1.2, status: 'INFO', msg: 'ℹ️ 12 entrée(s)' },
        { name: 'Critical services', cat: 'Performance', dur: 0.8, status: 'OK', msg: '✅ 9 services en état' },
        { name: 'Top processes', cat: 'Performance', dur: 0.5, status: 'INFO', msg: 'ℹ️ Snapshot capturé' },
        { name: 'RAM flush', cat: 'Performance', dur: 0.2, status: 'SKIP', msg: '⏭️ Opt-in (-ForceRAMFlush)' }
      ]},
      { name: 'Mises à jour', steps: [
        { name: 'Windows Update', cat: 'Updates', dur: 8.2, status: 'OK', msg: '✅ Système à jour' },
        { name: 'winget', cat: 'Updates', dur: 5.3, status: 'OK', msg: '✅ Paquets mis à jour' },
        { name: 'choco', cat: 'Updates', dur: 3.1, status: 'OK', msg: '✅ Paquets mis à jour' },
        { name: 'scoop', cat: 'Updates', dur: 1.8, status: 'SKIP', msg: '⏭️ Non installé' },
        { name: 'pip', cat: 'Updates', dur: 2.0, status: 'OK', msg: '✅ pip mis à jour' },
        { name: 'npm', cat: 'Updates', dur: 1.5, status: 'OK', msg: '✅ npm mis à jour' }
      ]},
      { name: 'Nettoyage disque', steps: [
        { name: 'Disk cleanup', cat: 'Cleanup', dur: 6.4, status: 'OK', msg: '✅ Libéré : 1.42 GB' },
        { name: 'Browser caches', cat: 'Cleanup', dur: 3.8, status: 'OK', msg: '✅ Libéré : 823 MB' },
        { name: 'DNS cache flush', cat: 'Network', dur: 0.3, status: 'OK', msg: '✅ Cache DNS vidé' }
      ]},
      { name: 'Défrag / TRIM', steps: [
        { name: 'Defrag/TRIM', cat: 'Storage', dur: 4.2, status: 'OK', msg: '✅ 2 volume(s) traités' }
      ]},
      { name: 'Réseau', steps: [
        { name: 'Network diagnostic', cat: 'Network', dur: 5.6, status: 'OK', msg: '✅ Latence 12.3ms | DNS 3/3' },
        { name: 'Network reset', cat: 'Network', dur: 0.1, status: 'OK', msg: '✅ Non nécessaire (réseau sain)' }
      ]}
    ];

    let stepIndex = 0;
    let delay = 0;
    const totalSteps = demoSections.reduce((sum, s) => sum + s.steps.length, 0);

    demoSections.forEach((section, si) => {
      delay += 300;
      setTimeout(() => {
        handleEvent({ type: 'section', name: section.name, number: si + 1, total: demoSections.length });
        addLog({ level: 'TITLE', message: `SECTION ${si + 1} — ${section.name}`, timestamp: now() });
      }, delay);

      section.steps.forEach((step) => {
        const idx = stepIndex++;
        delay += 200;
        const startDelay = delay;

        setTimeout(() => {
          handleEvent({
            type: 'step_start', name: step.name, category: step.cat, index: idx,
            progress: { completed: Math.max(0, idx - 1), total: totalSteps }
          });
          addLog({ level: 'STEP', message: `► ${step.name}`, timestamp: now() });
        }, startDelay);

        const fakeDur = Math.max(200, step.dur * 150);
        delay += fakeDur;

        setTimeout(() => {
          handleEvent({
            type: 'step_end', name: step.name, category: step.cat, status: 'Done',
            duration: step.dur, index: idx,
            progress: { completed: idx + 1, total: totalSteps }
          });
          addLog({ level: step.status === 'OK' ? 'OK' : step.status === 'WARN' ? 'WARN' : 'INFO', message: `${step.name}: ${step.msg}`, timestamp: now() });

          handleEvent({ type: 'result', key: step.name, status: step.status, message: step.msg, icon: '' });

          if (step.finding) {
            handleEvent({ type: 'finding', kind: 'security', ...step.finding, scores: { Security: 78, Performance: 100, Reliability: 85, Storage: 95 } });
          }
        }, delay);
      });
    });

    // Final done event
    delay += 500;
    setTimeout(() => {
      state.scores = { Security: 78, Performance: 100, Reliability: 85, Storage: 95 };
      handleEvent({
        type: 'done',
        success: true,
        partial: false,
        globalScore: 87,
        scores: state.scores,
        duration: 82.4,
        durationStr: '1m 22s',
        securityCount: state.findings.length,
        iocCount: 0,
        resultsCount: state.results.length,
        reportFile: 'C:\\MaintenanceLogs\\rapport_20260416.html',
        jsonFile: 'C:\\MaintenanceLogs\\rapport_20260416.json',
        logFile: 'C:\\MaintenanceLogs\\maintenance_20260416.log'
      });
      handleEvent({
        type: 'final_report',
        report: {
          version: 'demo',
          computer: 'DEMO-PC',
          user: 'Demo',
          duration: 82.4,
          globalScore: 87,
          scores: state.scores,
          results: state.results,
          securityFindings: state.findings,
          iocFindings: state.iocFindings,
          timeline: state.steps
        }
      });
      handleEvent({
        type: 'process_exit',
        code: 0,
        success: true,
        partial: false,
        status: 'success',
        doneReceived: true,
        reportLoaded: true,
        message: 'Démonstration terminée.'
      });
    }, delay);
  };

})();
