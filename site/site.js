/* gander official website interactive behavior
 * - Obsidian (warm terminal dark) / Paper (light) theme toggle with persistence
 * - Interactive Mini-gander live workbench on homepages
 * - Tabbed install commands & one-click copy buttons across all pages
 * - Screenshot gallery tabs & click-to-zoom lightbox
 */
(function () {
  var root = document.documentElement;
  root.classList.add('js-ready');

  // 1. Restore saved theme immediately
  var savedTheme = null;
  try { savedTheme = localStorage.getItem('gander-theme'); } catch (_) {}
  if (savedTheme === 'paper' || savedTheme === 'dark') {
    root.setAttribute('data-theme', savedTheme);
  }

  function currentTheme() {
    return root.getAttribute('data-theme') === 'paper' ? 'paper' : 'dark';
  }

  function updateThemeButtons() {
    var isPaper = currentTheme() === 'paper';
    document.querySelectorAll('[data-theme-toggle]').forEach(function (btn) {
      var label = btn.querySelector('[data-theme-label]');
      if (label) {
        label.textContent = isPaper
          ? (btn.dataset.labelDark || 'Terminal')
          : (btn.dataset.labelLight || 'Paper');
      }
      btn.setAttribute('aria-pressed', String(isPaper));
    });
  }

  function initThemeToggle() {
    updateThemeButtons();
    document.querySelectorAll('[data-theme-toggle]').forEach(function (btn) {
      btn.addEventListener('click', function () {
        var next = currentTheme() === 'paper' ? 'dark' : 'paper';
        root.setAttribute('data-theme', next);
        try { localStorage.setItem('gander-theme', next); } catch (_) {}
        updateThemeButtons();
      });
    });
  }

  // 2. Copy helper & auto-copy on standalone <pre> blocks
  function copyText(text, btn) {
    var done = function () {
      var orig = btn.dataset.origLabel || btn.textContent;
      btn.dataset.origLabel = orig;
      btn.textContent = btn.dataset.copiedLabel || 'copied ✓';
      btn.classList.add('copied');
      setTimeout(function () {
        btn.textContent = orig;
        btn.classList.remove('copied');
      }, 1500);
    };
    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(text).then(done).catch(done);
    } else {
      var ta = document.createElement('textarea');
      ta.value = text;
      ta.style.position = 'fixed';
      ta.style.opacity = '0';
      document.body.appendChild(ta);
      ta.select();
      try { document.execCommand('copy'); } catch (_) {}
      document.body.removeChild(ta);
      done();
    }
  }

  function initCopyButtons() {
    document.querySelectorAll('[data-copy-target]').forEach(function (btn) {
      btn.addEventListener('click', function () {
        var target = document.getElementById(btn.dataset.copyTarget);
        if (target) copyText(target.textContent.trim(), btn);
      });
    });

    // Enhance standalone <pre> blocks on subpages and usage section
    var lang = (document.documentElement.lang || 'en').toLowerCase();
    var copyLabel = lang.startsWith('zh') ? '复制' : lang.startsWith('ja') ? 'コピー' : lang.startsWith('ko') ? '복사' : 'copy';
    var copiedLabel = lang.startsWith('zh') ? '已复制 ✓' : lang.startsWith('ja') ? 'コピー済 ✓' : lang.startsWith('ko') ? '복사됨 ✓' : 'copied ✓';

    document.querySelectorAll('pre').forEach(function (pre) {
      if (pre.classList.contains('tui-json-view') || pre.classList.contains('mini-code')) return;
      if (pre.closest('.install-pane') || pre.closest('.pre-wrap')) return;
      var wrap = document.createElement('div');
      wrap.className = 'pre-wrap';
      pre.parentNode.insertBefore(wrap, pre);
      wrap.appendChild(pre);
      var btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'copy-btn';
      btn.textContent = copyLabel;
      btn.dataset.copiedLabel = copiedLabel;
      btn.addEventListener('click', function () {
        copyText(pre.textContent.trim(), btn);
      });
      wrap.appendChild(btn);
    });
  }

  // 3. Hero quick-install tabs & full tabbed installer
  function initInstallTabs() {
    document.querySelectorAll('[data-hero-tabs]').forEach(function (tabs) {
      var cmdEl = document.getElementById(tabs.dataset.heroTabs);
      var buttons = tabs.querySelectorAll('button[data-cmd]');
      buttons.forEach(function (btn) {
        btn.addEventListener('click', function () {
          buttons.forEach(function (b) { b.classList.remove('active'); });
          btn.classList.add('active');
          if (cmdEl) cmdEl.textContent = btn.dataset.cmd;
        });
      });
    });

    document.querySelectorAll('[data-install-shell]').forEach(function (shell) {
      var buttons = shell.querySelectorAll('.tab-bar button[data-panel]');
      var panes = shell.querySelectorAll('.install-pane[data-panel]');
      buttons.forEach(function (btn) {
        btn.addEventListener('click', function () {
          var key = btn.dataset.panel;
          buttons.forEach(function (b) { b.classList.toggle('active', b === btn); });
          panes.forEach(function (p) { p.classList.toggle('active', p.dataset.panel === key); });
        });
      });
    });
  }

  // 4. Lightbox for screenshots
  function initLightbox() {
    var lb = document.getElementById('ganderLightbox');
    if (!lb) {
      lb = document.createElement('div');
      lb.id = 'ganderLightbox';
      lb.className = 'lightbox';
      lb.setAttribute('role', 'dialog');
      lb.setAttribute('aria-modal', 'true');
      lb.innerHTML = '<button type="button" class="lightbox-close" aria-label="Close">ESC ×</button><img src="" alt="">';
      document.body.appendChild(lb);
    }
    var lbImg = lb.querySelector('img');
    var closeBtn = lb.querySelector('.lightbox-close');

    function openLb(src, alt) {
      lbImg.src = src;
      lbImg.alt = alt || '';
      lb.classList.add('open');
    }
    function closeLb() {
      lb.classList.remove('open');
    }

    closeBtn.addEventListener('click', closeLb);
    lb.addEventListener('click', function (e) { if (e.target === lb) closeLb(); });
    document.addEventListener('keydown', function (e) { if (e.key === 'Escape') closeLb(); });

    // Screenshot gallery tabs on homepage
    var shotImg = document.getElementById('shotImg');
    var shotCap = document.getElementById('shotCap');
    var shotZoom = document.getElementById('openLightboxBtn');
    var shotTabs = document.querySelectorAll('#shotTabs button[data-src]');
    var shotThumbs = document.querySelectorAll('.shot-thumb[data-src]');

    function selectShot(src, cap, idx) {
      if (shotImg) shotImg.src = src;
      if (shotCap && cap) shotCap.textContent = cap;
      shotTabs.forEach(function (b, i) { b.classList.toggle('active', i === idx); });
      shotThumbs.forEach(function (a, i) { a.classList.toggle('active', i === idx); });
    }

    shotTabs.forEach(function (btn, idx) {
      btn.addEventListener('click', function () {
        selectShot(btn.dataset.src, btn.dataset.cap, idx);
      });
    });
    shotThumbs.forEach(function (a, idx) {
      a.addEventListener('click', function (e) {
        if (shotImg) {
          e.preventDefault();
          selectShot(a.dataset.src, a.dataset.cap, idx);
        }
      });
    });
    if (shotImg) shotImg.addEventListener('click', function () { openLb(shotImg.src, shotImg.alt); });
    if (shotZoom && shotImg) shotZoom.addEventListener('click', function () { openLb(shotImg.src, shotImg.alt); });

    // Click-to-zoom on subpage screenshots
    document.querySelectorAll('.subpage figure img').forEach(function (img) {
      img.addEventListener('click', function () { openLb(img.src, img.alt); });
    });
  }

  // 5. Interactive Mini-Gander Workbench on homepages
  function initWorkbench() {
    var wb = document.getElementById('workbench');
    if (!wb) return;

    var PROCS = [
      { pid: 9813, user: 'panda', cpu: '53.0', mem: '2.8', rss: '229M', virt: '412G', time: '00:03.46', up: '14m', nice: 0, thr: 26, state: 'R running', name: 'rust-analyzer', cmd: '/Users/panda/.cargo/bin/rust-analyzer --log-file /tmp/ra.log', cores: '0-7', depth: 0 },
      { pid: 50000, user: 'panda', cpu: '1.2', mem: '2.7', rss: '221M', virt: '408G', time: '03:34.38', up: '4h 12m', nice: 0, thr: 18, state: 'S sleeping', name: 'gander', cmd: '/usr/local/bin/gander --delay 500 --layout panels', cores: 'any', depth: 0 },
      { pid: 58022, user: 'panda', cpu: '2.1', mem: '2.1', rss: '174M', virt: '424G', time: '08:17.88', up: '1h 21m', nice: 0, thr: 12, state: 'S sleeping', name: 'node', cmd: '/Users/panda/.nvm/versions/node/v22/bin/node ./scripts/server.mjs --port 8899', cores: 'any', depth: 1 },
      { pid: 9787, user: 'panda', cpu: '18.6', mem: '2.6', rss: '214M', virt: '419G', time: '00:02.02', up: '2h 05m', nice: 0, thr: 34, state: 'R running', name: 'Google Chrome', cmd: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome --disable-background-networking', cores: 'any', depth: 0 },
      { pid: 9803, user: 'panda', cpu: '15.7', mem: '1.6', rss: '132M', virt: '398G', time: '00:01.88', up: '2h 05m', nice: 0, thr: 19, state: 'S sleeping', name: 'Chrome Helper', cmd: '/Applications/Google Chrome.app/Contents/Frameworks/Helpers/Google Chrome Helper (Renderer)', cores: 'any', depth: 1 },
      { pid: 9840, user: 'panda', cpu: '0.6', mem: '0.3', rss: '22M', virt: '415G', time: '00:00.13', up: '3s', nice: 0, thr: 6, state: 'S sleeping', name: 'Keychain Circle', cmd: '/System/Library/CoreServices/Keychain Circle Notification.app/Contents/MacOS/Keychain Circle', cores: 'any', depth: 0 },
      { pid: 46926, user: 'panda', cpu: '0.2', mem: '0.9', rss: '74M', virt: '401G', time: '00:27.32', up: '4d 2h', nice: 0, thr: 15, state: 'S sleeping', name: 'dockerd', cmd: '/Applications/Docker.app/Contents/MacOS/com.docker.backend services', cores: 'any', depth: 0 },
      { pid: 2032, user: 'panda', cpu: '1.8', mem: '0.5', rss: '41M', virt: '404G', time: '117:30.25', up: '4d 3h', nice: 0, thr: 9, state: 'S sleeping', name: 'ghostty', cmd: '/Applications/Ghostty.app/Contents/MacOS/ghostty --font-size=13', cores: 'any', depth: 0 },
      { pid: 9781, user: 'panda', cpu: '23.5', mem: '0.4', rss: '34M', virt: '390G', time: '00:00.89', up: '12s', nice: 0, thr: 8, state: 'R running', name: 'cargo', cmd: 'cargo build --release --locked --bin gander', cores: '0-7', depth: 1 },
      { pid: 1, user: 'root', cpu: '0.0', mem: '0.1', rss: '9M', virt: '390G', time: '00:44.12', up: '4d 3h', nice: 0, thr: 4, state: 'S sleeping', name: 'launchd', cmd: '/sbin/launchd', cores: 'any', depth: 0 }
    ];

    var state = { layout: 'panels', tree: false, json: false, filter: '', selectedPid: 58022 };
    var tuiRows = document.getElementById('tuiRows');
    var tuiInspector = document.getElementById('tuiInspector');
    var tuiBody = document.getElementById('tuiBody');
    var htopHeader = document.getElementById('htopHeader');
    var tuiJson = document.getElementById('tuiJson');
    var tuiStatus = document.getElementById('tuiStatus');
    var filterBar = document.getElementById('filterBar');
    var filterInput = document.getElementById('filterInput');
    var filterCount = document.getElementById('filterCount');
    var modeInteractive = document.getElementById('modeInteractive');
    var modeVideo = document.getElementById('modeVideo');
    var tuiContainer = document.getElementById('tuiContainer');
    var videoContainer = document.getElementById('videoContainer');

    function filteredProcs() {
      var q = state.filter.trim().toLowerCase();
      if (!q) return PROCS;
      var terms = q.split('|').filter(Boolean);
      return PROCS.filter(function (p) {
        return terms.some(function (t) {
          return p.cmd.toLowerCase().indexOf(t) !== -1 || p.name.toLowerCase().indexOf(t) !== -1;
        });
      });
    }

    function renderTui() {
      var list = filteredProcs();
      if (list.length && !list.some(function (p) { return p.pid === state.selectedPid; })) {
        state.selectedPid = list[0].pid;
      }

      tuiBody.style.display = state.json ? 'none' : 'grid';
      htopHeader.classList.toggle('visible', !state.json && state.layout === 'htop');
      tuiBody.classList.toggle('layout-htop', state.layout === 'htop');
      tuiJson.classList.toggle('visible', state.json);

      document.getElementById('btnPanels').classList.toggle('active', !state.json && state.layout === 'panels');
      document.getElementById('btnHtop').classList.toggle('active', !state.json && state.layout === 'htop');
      document.getElementById('btnTree').classList.toggle('active', !state.json && state.tree);
      document.getElementById('btnJson').classList.toggle('active', state.json);
      document.getElementById('btnFilter').classList.toggle('active', filterBar.classList.contains('open'));

      if (state.json) {
        var sample = list.slice(0, 4).map(function (p) {
          return {
            pid: p.pid, user: p.user, comm: p.name,
            cpu_pct: Number(p.cpu), mem_pct: Number(p.mem),
            state: p.state.split(' ')[0], threads: p.thr, cmdline: p.cmd
          };
        });
        var raw = JSON.stringify({ schema_version: 1, mode: 'batch', processes: sample }, null, 2)
          .replace(/"([^"]+)":/g, '<span class="j-key">"$1"</span>:')
          .replace(/: "([^"]+)"/g, ': <span class="j-str">"$1"</span>')
          .replace(/: (\d+(\.\d+)?)/g, ': <span class="j-num">$1</span>');
        tuiJson.innerHTML = '<span style="color:#8c7b6c">$ gander --json --limit 4</span>\n' + raw;
        tuiStatus.textContent = 'mode: --json batch';
        return;
      }

      filterCount.textContent = list.length + ' / ' + PROCS.length;
      tuiRows.innerHTML = list.map(function (p) {
        var prefix = state.tree
          ? (p.depth ? '<span class="tree-branch">└─</span>' : '<span class="tree-branch">├─</span>')
          : '';
        return '<div class="tui-row' + (p.pid === state.selectedPid ? ' selected' : '') + '" data-pid="' + p.pid + '">' +
          '<span>' + p.pid + '</span><span>' + p.user + '</span><span>' + p.cpu + '</span><span>' + p.mem + '</span><span>' + p.time + '</span>' +
          '<span class="cmd">' + prefix + p.cmd + '</span></div>';
      }).join('');

      var sel = list.find(function (p) { return p.pid === state.selectedPid; }) || PROCS[0];
      tuiInspector.innerHTML =
        '<div class="insp-head">' + sel.pid + ' ' + sel.name + '</div>' +
        '<div class="insp-cmd">' + sel.cmd + '</div>' +
        '<div class="insp-grid">' +
        '<span>USER</span><b>' + sel.user + '</b>' +
        '<span>STATE</span><b>' + sel.state + '</b>' +
        '<span>CPU</span><b>' + sel.cpu + '%</b>' +
        '<span>MEM</span><b>' + sel.mem + '% (' + sel.rss + ')</b>' +
        '<span>VIRT</span><b>' + sel.virt + '</b>' +
        '<span>TIME</span><b>' + sel.time + '</b>' +
        '<span>UP</span><b>' + sel.up + '</b>' +
        '<span>NICE</span><b>' + sel.nice + '</b>' +
        '<span>THR</span><b>' + sel.thr + '</b>' +
        '</div>' +
        '<div class="insp-badge"><span>affinity:</span><code>cores ' + sel.cores + '</code><code>L: htop</code></div>';

      tuiStatus.textContent = 'layout: ' + state.layout + (state.tree ? ' + tree' : '') + ' · pid ' + sel.pid;
    }

    tuiRows.addEventListener('click', function (e) {
      var row = e.target.closest('.tui-row');
      if (!row) return;
      state.selectedPid = Number(row.dataset.pid);
      renderTui();
    });

    document.getElementById('btnPanels').addEventListener('click', function () { state.json = false; state.layout = 'panels'; renderTui(); });
    document.getElementById('btnHtop').addEventListener('click', function () { state.json = false; state.layout = 'htop'; renderTui(); });
    document.getElementById('btnTree').addEventListener('click', function () { state.json = false; state.tree = !state.tree; renderTui(); });
    document.getElementById('btnJson').addEventListener('click', function () { state.json = !state.json; renderTui(); });
    document.getElementById('btnFilter').addEventListener('click', function () {
      state.json = false;
      filterBar.classList.toggle('open');
      if (filterBar.classList.contains('open')) filterInput.focus();
      renderTui();
    });
    document.getElementById('clearFilterBtn').addEventListener('click', function () {
      state.filter = ''; filterInput.value = ''; filterBar.classList.remove('open'); renderTui();
    });
    filterInput.addEventListener('input', function (e) { state.filter = e.target.value; renderTui(); });

    modeInteractive.addEventListener('click', function () {
      modeInteractive.classList.add('active'); modeVideo.classList.remove('active');
      tuiContainer.style.display = 'flex'; videoContainer.classList.remove('visible');
    });
    modeVideo.addEventListener('click', function () {
      modeVideo.classList.add('active'); modeInteractive.classList.remove('active');
      tuiContainer.style.display = 'none'; videoContainer.classList.add('visible');
      var v = videoContainer.querySelector('video');
      if (v) v.play().catch(function () {});
    });

    document.addEventListener('keydown', function (e) {
      if (document.activeElement === filterInput) {
        if (e.key === 'Escape') {
          state.filter = ''; filterInput.value = ''; filterBar.classList.remove('open'); filterInput.blur(); renderTui();
        }
        return;
      }
      if (e.target && (e.target.tagName === 'INPUT' || e.target.tagName === 'TEXTAREA' || e.target.tagName === 'SELECT')) return;
      if (videoContainer.classList.contains('visible')) return;
      var rect = wb.getBoundingClientRect();
      if (rect.bottom < 0 || rect.top > window.innerHeight) return;

      var list = filteredProcs();
      var idx = list.findIndex(function (p) { return p.pid === state.selectedPid; });
      if (e.key === 'ArrowDown' || e.key === 'j') {
        e.preventDefault();
        if (idx < list.length - 1) { state.selectedPid = list[idx + 1].pid; renderTui(); }
      } else if (e.key === 'ArrowUp' || e.key === 'k') {
        e.preventDefault();
        if (idx > 0) { state.selectedPid = list[idx - 1].pid; renderTui(); }
      } else if (e.key === 'L' || e.key === 'l') {
        state.json = false; state.layout = state.layout === 'panels' ? 'htop' : 'panels'; renderTui();
      } else if (e.key === 't') {
        state.json = false; state.tree = !state.tree; renderTui();
      } else if (e.key === '/') {
        e.preventDefault(); state.json = false; filterBar.classList.add('open'); filterInput.focus(); renderTui();
      }
    });

    renderTui();
  }

  document.addEventListener('DOMContentLoaded', function () {
    initThemeToggle();
    initCopyButtons();
    initInstallTabs();
    initLightbox();
    initWorkbench();
  });
})();
