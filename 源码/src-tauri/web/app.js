(function () {
  'use strict';

  const $ = (sel, root) => (root || document).querySelector(sel);
  const content = $('#content');
  const fileInput = $('#file-input');
  const dirInput = $('#dir-input');

  const ICONS = {
    home: '<path d="M3 10.5 12 3l9 7.5"/><path d="M5 9.5V21h14V9.5"/>',
    folder: '<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>',
    file: '<path d="M6 2h8l4 4v16H6z"/><path d="M14 2v5h5"/>',
    download: '<path d="M12 3v12"/><path d="m7 11 5 5 5-5"/><path d="M4 21h16"/>',
    upload: '<path d="M12 16V4"/><path d="m7 9 5-5 5 5"/><path d="M4 21h16"/>',
    refresh: '<path d="M20 12a8 8 0 1 1-2.3-5.7"/><path d="M20 4v5h-5"/>',
    select: '<rect x="3" y="3" width="18" height="18" rx="4"/><path d="m8 12 3 3 5-6"/>',
    help: '<circle cx="12" cy="12" r="9"/><path d="M9.5 9.5a2.5 2.5 0 1 1 3.5 2.3c-.7.4-1 .9-1 1.7"/><path d="M12 17h.01"/>',
    more: '<circle cx="5" cy="12" r="1"/><circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/>',
    back: '<path d="M15 18l-6-6 6-6"/>',
    lock: '<rect x="4" y="10" width="16" height="11" rx="2"/><path d="M8 10V7a4 4 0 0 1 8 0v3"/>',
    folderPlus: '<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/><path d="M12 11v6"/><path d="M9 14h6"/>',
    folderUp: '<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/><path d="M12 17v-6"/><path d="m9 14 3-3 3 3"/>',
    trash: '<path d="M4 7h16"/><path d="M9 7V4h6v3"/><path d="M6 7l1 14h10l1-14"/><path d="M10 11v6"/><path d="M14 11v6"/>',
    pencil: '<path d="M4 20h4L20 8l-4-4L4 16z"/><path d="m14 6 4 4"/>',
    x: '<path d="M6 6l12 12"/><path d="M18 6 6 18"/>',
    archive: '<rect x="3" y="4" width="18" height="5" rx="1"/><path d="M5 9v11h14V9"/><path d="M10 13h4"/>',
    check: '<path d="m5 12 4 4L19 6"/>',
    chevron: '<path d="m9 18 6-6-6-6"/>',
    globe: '<circle cx="12" cy="12" r="9"/><path d="M3 12h18"/><path d="M12 3a15 15 0 0 1 0 18"/><path d="M12 3a15 15 0 0 0 0 18"/>',
    search: '<circle cx="11" cy="11" r="7"/><path d="m20 20-3.6-3.6"/>',
    user: '<circle cx="12" cy="8" r="4"/><path d="M4 21c0-4 3.6-7 8-7s8 3 8 7"/>',
  };

  const state = {
    info: null,
    share: null,
    path: '',
    entries: [],
    total: 0,
    hasMore: false,
    loadingMore: false,
    selectMode: false,
    selected: new Set(),
    query: '',
    searchEntries: [],
    searchTotal: 0,
    searchTruncated: false,
    searchLoading: false,
    searchMode: '',
    homeResults: [],
    homeSkipped: [],
  };
  let renderSeq = 0;
  let searchSeq = 0;
  let searchTimer = 0;
  let composingSearch = false;
  let autoRetryTimer = 0;
  let autoRetryLeft = 0;
  let autoRetryAttempts = 0;
  let lastDownloadKey = '';
  let lastDownloadAt = 0;
  let pendingSearchQuery = '';
  let pendingSearchShare = '';

  // ---------- 基础工具 ----------
  function esc(value) {
    return String(value === null || value === undefined ? '' : value).replace(/[&<>"']/g, (c) => ({
      '&': '&amp;',
      '<': '&lt;',
      '>': '&gt;',
      '"': '&quot;',
      "'": '&#39;',
    }[c]));
  }
  const escAttr = esc;

  function icon(name, cls) {
    const path = ICONS[name] || '';
    return '<svg class="ico ' + (cls || '') + '" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' + path + '</svg>';
  }

  function fmtSize(n) {
    if (n === null || n === undefined) return '—';
    if (n === 0) return '0 B';
    const units = ['B', 'KB', 'MB', 'GB', 'TB'];
    let v = n;
    let i = 0;
    while (v >= 1024 && i < units.length - 1) {
      v /= 1024;
      i += 1;
    }
    return (i === 0 || v >= 10 ? Math.round(v) : v.toFixed(1)) + ' ' + units[i];
  }

  function joinPath(base, name) {
    return base ? base + '/' + name : name;
  }

  function tokenKey(id) {
    return 'ta-token:' + id;
  }
  function getToken(id) {
    try {
      return sessionStorage.getItem(tokenKey(id)) || '';
    } catch (_) {
      return '';
    }
  }
  function setToken(id, token) {
    try {
      if (token) sessionStorage.setItem(tokenKey(id), token);
      else sessionStorage.removeItem(tokenKey(id));
    } catch (_) {}
  }

  // ---------- 账号会话 ----------
  // 开启「访问控制」后，所有接口都要带上登录令牌；没开启时这一段完全不参与。
  const USER_KEY = 'ta-user-token';
  let userToken = '';
  let currentUser = null;
  try {
    userToken = localStorage.getItem(USER_KEY) || '';
  } catch (_) {}

  function setUserToken(token) {
    userToken = token || '';
    try {
      if (userToken) localStorage.setItem(USER_KEY, userToken);
      else localStorage.removeItem(USER_KEY);
    } catch (_) {}
  }

  function authToken(shareId) {
    return userToken || getToken(shareId);
  }

  function apiUrl(path, params) {
    const qs = new URLSearchParams();
    Object.keys(params || {}).forEach((k) => {
      const v = params[k];
      if (v !== undefined && v !== null) qs.set(k, String(v));
    });
    return path + (qs.toString() ? '?' + qs.toString() : '');
  }

  async function request(path, opts) {
    const options = opts || {};
    const method = options.method || 'GET';
    let params = options.params;
    let body = options.json;
    // 登录态统一注入，省得每个调用点都记得带 token（各接口都接受 token 字段）
    if (userToken && path !== '/api/login') {
      if (method === 'GET') {
        params = Object.assign({}, params || {}, { token: userToken });
      } else if (body && typeof body === 'object') {
        body = Object.assign({}, body, { token: userToken });
      }
    }
    const init = { method: method };
    if (body !== undefined) {
      init.headers = { 'Content-Type': 'application/json' };
      init.body = JSON.stringify(body);
    }
    const controller = new AbortController();
    init.signal = controller.signal;
    const timer = window.setTimeout(function () {
      controller.abort();
    }, options.timeout || 120000);
    let res;
    try {
      res = await fetch(apiUrl(path, params), init);
    } catch (e) {
      if (e && e.name === 'AbortError') {
        const err = new Error('请求超时，请检查网络后重试');
        err.code = 'TIMEOUT';
        throw err;
      }
      const err = new Error('网络连接失败，请确认电脑上的服务还在运行');
      err.code = 'NETWORK';
      throw err;
    } finally {
      window.clearTimeout(timer);
    }
    if (!res.ok) {
      let code = 'HTTP_' + res.status;
      let message = '请求失败（' + res.status + '）';
      try {
        const data = await res.json();
        if (data && data.message) message = data.message;
        if (data && data.code) code = data.code;
      } catch (_) {}
      const err = new Error(message);
      err.code = code;
      err.status = res.status;
      throw err;
    }
    return res.json();
  }

  // ---------- 路由 ----------
  function parseRoute() {
    const hash = location.hash || '';
    const m = hash.match(/^#\/s\/([^/]+)(?:\/(.+))?$/);
    if (m) {
      let path = '';
      let shareId = '';
      try {
        shareId = decodeURIComponent(m[1]);
        if (m[2]) path = decodeURIComponent(m[2]);
      } catch (_) {
        return { view: 'home' };
      }
      return { view: 'browse', shareId: shareId, path: path };
    }
    return { view: 'home' };
  }

  function navigateHome() {
    resetSearchState();
    if (location.hash && location.hash !== '#/') location.hash = '#/';
    else render();
  }

  function navigateToPath(p) {
    if (!state.share) return;
    resetSearchState();
    const hash = '#/s/' + encodeURIComponent(state.share.id) + (p ? '/' + encodeURIComponent(p) : '');
    if (location.hash === hash) {
      loadList(++renderSeq);
    } else {
      location.hash = hash;
    }
  }

  // ---------- 搜索 ----------
  function isSearching() {
    return !!state.query.trim();
  }

  function resetSearchState() {
    state.query = '';
    state.searchEntries = [];
    state.searchTotal = 0;
    state.searchTruncated = false;
    state.searchLoading = false;
    state.searchMode = '';
    state.homeResults = [];
    state.homeSkipped = [];
    pendingSearchQuery = '';
    pendingSearchShare = '';
    searchSeq += 1;
    if (searchTimer) {
      window.clearTimeout(searchTimer);
      searchTimer = 0;
    }
  }

  function setCountText(text) {
    const el = document.getElementById('count-text');
    if (el) el.textContent = text;
  }

  function searchBoxHtml() {
    return (
      '<label class="search-box">' + icon('search', 'search-ico') +
      '<input id="search-input" class="search-input" type="text" enterkeyhint="search" aria-label="搜索文件名" placeholder="搜索文件名：空格分词、* ? 通配、regex: 正则" autocomplete="off" spellcheck="false" value="' + escAttr(state.query) + '" />' +
      '<button class="search-clear' + (state.query ? '' : ' hidden') + '" type="button" data-act="search-clear" aria-label="清空搜索">' + icon('x') + '</button>' +
      '</label>'
    );
  }

  function parseSearchTerms(raw) {
    const terms = [];
    let cur = '';
    let quoted = false;
    for (const ch of raw) {
      if (ch === '"') {
        quoted = !quoted;
      } else if (!quoted && /\s/.test(ch)) {
        if (cur) {
          terms.push(cur);
          cur = '';
        }
      } else {
        cur += ch;
      }
    }
    if (cur) terms.push(cur);
    return terms;
  }

  function escRe(s) {
    return s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  }

  function globToRe(term) {
    let out = '';
    for (const ch of term) {
      if (ch === '*') out += '.*';
      else if (ch === '?') out += '.';
      else out += escRe(ch);
    }
    return out;
  }

  function matchRanges(name, re) {
    const out = [];
    let m;
    let guard = 0;
    re.lastIndex = 0;
    while ((m = re.exec(name)) && guard < 200) {
      guard += 1;
      if (m[0].length) out.push([m.index, m.index + m[0].length]);
      else re.lastIndex += 1;
    }
    return out;
  }

  function mergeRanges(ranges) {
    ranges.sort((a, b) => a[0] - b[0] || b[1] - a[1]);
    const out = [];
    for (const r of ranges) {
      const last = out[out.length - 1];
      if (last && r[0] <= last[1]) last[1] = Math.max(last[1], r[1]);
      else out.push([r[0], r[1]]);
    }
    return out;
  }

  // 与后端同一套规则：regex: 正则；否则空格分词、引号短语、* ? 通配
  function highlightHit(name, query) {
    const raw = (query || '').trim();
    if (!raw) return esc(name);
    let ranges = [];
    try {
      if (/^regex:/i.test(raw)) {
        const pattern = raw.slice(6).trim();
        if (pattern) {
          let re;
          try {
            re = new RegExp(pattern, 'giu');
          } catch (_) {
            re = new RegExp(pattern, 'gi');
          }
          ranges = matchRanges(name, re);
        }
      } else {
        for (const term of parseSearchTerms(raw)) {
          const re = new RegExp(/[*?]/.test(term) ? globToRe(term) : escRe(term), 'gi');
          ranges = ranges.concat(matchRanges(name, re));
        }
      }
    } catch (_) {
      ranges = [];
    }
    ranges = mergeRanges(ranges);
    if (!ranges.length) return esc(name);
    let html = '';
    let pos = 0;
    for (const [start, end] of ranges) {
      html += esc(name.slice(pos, start)) + '<span class="hit">' + esc(name.slice(start, end)) + '</span>';
      pos = end;
    }
    return html + esc(name.slice(pos));
  }

  function searchRowHtml(e) {
    const slash = e.path.lastIndexOf('/');
    const loc = slash >= 0 ? e.path.slice(0, slash) : '';
    const meta = '位置：' + (loc || '共享根目录');
    return (
      '<div class="file-row search-row">' +
      '<span class="file-ico ' + (e.isDir ? 'dir' : '') + '">' + icon(e.isDir ? 'folder' : 'file') + '</span>' +
      '<button class="file-main" data-act="search-open" data-path="' + escAttr(e.path) + '">' +
      '<span class="file-name" title="' + escAttr(e.path) + '">' + highlightHit(e.name, state.query) + '</span>' +
      '<span class="file-meta">' + esc(meta) + '</span></button>' +
      '<span class="file-size">' + (e.isDir ? '—' : esc(fmtSize(e.size))) + '</span>' +
      '<span class="file-time">' + esc(e.modified || '') + '</span>' +
      '<div class="row-actions">' +
      (e.isDir
        ? '<button class="icon-btn" type="button" data-act="search-download" data-path="' + escAttr(e.path) + '" title="打包下载" aria-label="打包下载">' + icon('archive') + '</button>'
        : '<button class="icon-btn" type="button" data-act="search-reveal" data-path="' + escAttr(e.path) + '" title="打开所在文件夹" aria-label="打开所在文件夹">' + icon('folder') + '</button>' +
          '<button class="icon-btn" type="button" data-act="search-download" data-path="' + escAttr(e.path) + '" title="下载" aria-label="下载">' + icon('download') + '</button>') +
      '</div></div>'
    );
  }

  function paintSearchFoot() {
    const host = document.getElementById('load-more');
    if (!host) return;
    if (state.searchLoading) {
      host.innerHTML = '';
      return;
    }
    host.innerHTML = state.searchTruncated
      ? '<div class="list-foot">结果太多，已截断，请用更具体的关键词（已显示 ' + state.searchTotal + ' 条）</div>'
      : '';
  }

  function paintSearchResults() {
    const list = document.getElementById('file-list');
    if (!list) return;
    list.classList.remove('selecting');
    setCountText(state.searchLoading ? '搜索中…' : state.searchTotal + ' 条结果' + (state.searchMode === 'regex' ? ' · 正则' : ''));
    if (state.searchLoading) {
      list.innerHTML = skeletonRows();
    } else if (!state.searchEntries.length) {
      list.innerHTML = stateBox('search', '没有找到相关文件', '换个关键词试试：空格分开多个词表示同时包含，支持 * ? 通配符，或以 regex: 开头使用正则。');
    } else {
      list.innerHTML = listHeadHtml() + state.searchEntries.map(searchRowHtml).join('');
    }
    paintSearchFoot();
  }

  async function doSearch(keyword) {
    stopAutoRetryTimer();
    const share = state.share;
    const q = (keyword !== undefined ? keyword : state.query).trim();
    if (!share || !q) return;
    if (share.hasPassword && !getToken(share.id)) {
      // 记住这次搜索，密码验证通过后自动接着搜
      pendingSearchQuery = q;
      pendingSearchShare = share.id;
      askPassword(share);
      return;
    }
    if (state.selectMode) {
      state.selectMode = false;
      state.selected.clear();
      updateSelectButton();
      paintBatchBar();
    }
    state.query = keyword !== undefined ? keyword : state.query;
    state.searchLoading = true;
    const seq = ++searchSeq;
    if (state.searchEntries.length) {
      // 换关键词时保留上一轮结果，只把计数改成「搜索中…」，避免整页闪骨架
      setCountText('搜索中…');
      const foot = document.getElementById('load-more');
      if (foot) foot.innerHTML = '';
    } else {
      paintSearchResults();
    }
    try {
      const data = await request('/api/search', {
        params: { share: share.id, token: getToken(share.id), q: q },
      });
      if (seq !== searchSeq || !state.share || state.share.id !== share.id || state.query.trim() !== q) return;
      resetAutoRetry();
      state.searchLoading = false;
      state.searchEntries = data.entries || [];
      state.searchTotal = typeof data.total === 'number' ? data.total : state.searchEntries.length;
      state.searchTruncated = !!data.truncated;
      state.searchMode = data.mode || 'terms';
      paintSearchResults();
    } catch (e) {
      if (seq !== searchSeq) return;
      state.searchLoading = false;
      if (e.code === 'AUTH_REQUIRED') {
        if (userToken) {
          sessionExpired();
          return;
        }
        setToken(share.id, '');
        render();
        return;
      }
      if (e.code === 'NOT_FOUND') {
        toast(e.message, 'bad');
        state.info = null;
        navigateHome();
        return;
      }
      const net = isNetError(e);
      setCountText('搜索失败');
      const list = document.getElementById('file-list');
      if (list) {
        list.classList.remove('selecting');
        list.innerHTML = stateBox('search', '搜索失败', e.message, false,
          (net ? retryNoteHtml() : '') + '<button class="btn" data-act="search-retry">重试</button>');
      }
      const host = document.getElementById('load-more');
      if (host) host.innerHTML = '';
      if (net) {
        scheduleAutoRetry(function () {
          doSearch(q);
        });
      }
    }
  }

  function onSearchInput(value) {
    stopAutoRetryTimer();
    state.query = value;
    const clearBtn = document.querySelector('.search-clear');
    if (clearBtn) clearBtn.classList.toggle('hidden', !value);
    if (searchTimer) {
      window.clearTimeout(searchTimer);
      searchTimer = 0;
    }
    const q = value.trim();
    if (!q) {
      resetSearchState();
      if (!state.share) {
        paintHomeList();
      } else if (!state.selectMode) {
        paintRows();
        paintBatchBar();
        updateLoadMore();
        setCountText(state.total + ' 项');
      }
      return;
    }
    if (!state.share) {
      searchTimer = window.setTimeout(function () {
        doHomeSearch(q);
      }, 300);
      return;
    }
    searchTimer = window.setTimeout(function () {
      doSearch(q);
    }, 300);
  }

  // ---------- 首页跨共享搜索 ----------
  function homeHeadHtml(sub) {
    const actions = '<button class="btn btn-sm btn-ghost" data-act="reload-home">' + icon('refresh') + '刷新</button><span id="user-slot">' + userChipHtml() + '</span>';
    return (
      '<header class="page-head browse-head"><div class="crumb-row"><div class="head-text"><h1>共享目录</h1>' +
      (sub ? '<p class="sub">' + esc(sub) + '</p>' : '') +
      '</div><div class="head-tools">' + actions + '</div></div>' +
      '<div class="search-row">' + searchBoxHtml() + '</div></header>'
    );
  }

  function paintHomeList() {
    const host = document.getElementById('home-body');
    if (!host) return;
    paintUserChip();
    const info = state.info;
    if (!info) {
      host.innerHTML = skeletonCards(3);
      return;
    }
    host.innerHTML = info.shares.length
      ? '<div class="share-grid">' + info.shares.map(shareCard).join('') + '</div>'
      : stateBox('folder', '还没有共享目录', '到电脑上打开「传输助手」，在「共享目录」里添加要共享的文件夹，这里会自动出现。', false, '<button class="btn" data-act="reload-home">刷新</button>');
  }

  function goToSharePath(shareId, p) {
    location.hash = '#/s/' + encodeURIComponent(shareId) + (p ? '/' + encodeURIComponent(p) : '');
  }

  // 共享文件夹被移动/删除时，点击目录卡片直接提示，不要进到一个打不开的页面。
  function openShare(shareId) {
    const info = state.info;
    const share = info && Array.isArray(info.shares)
      ? info.shares.find(function (s) { return s.id === shareId; })
      : null;
    if (share && share.exists === false) {
      toast('「' + share.name + '」的文件夹不存在，可能已被移动或删除，请联系电脑上的管理员', 'bad');
      return;
    }
    location.hash = '#/s/' + encodeURIComponent(shareId);
  }

  function homeSearchRowHtml(e) {
    const slash = e.path.lastIndexOf('/');
    const loc = slash >= 0 ? e.path.slice(0, slash) : '';
    const meta = '位置：' + e.shareName + (loc ? ' / ' + loc : ' / 根目录');
    return (
      '<div class="file-row search-row">' +
      '<span class="file-ico ' + (e.isDir ? 'dir' : '') + '">' + icon(e.isDir ? 'folder' : 'file') + '</span>' +
      '<button class="file-main" data-act="home-open" data-share="' + escAttr(e.shareId) + '" data-path="' + escAttr(e.path) + '">' +
      '<span class="file-name" title="' + escAttr(e.shareName + ' / ' + e.path) + '">' + highlightHit(e.name, state.query) + '</span>' +
      '<span class="file-meta">' + esc(meta) + '</span></button>' +
      '<span class="file-size">' + (e.isDir ? '—' : esc(fmtSize(e.size))) + '</span>' +
      '<span class="file-time">' + esc(e.modified || '') + '</span>' +
      '<div class="row-actions">' +
      (e.isDir
        ? '<button class="icon-btn" type="button" data-act="home-download" data-share="' + escAttr(e.shareId) + '" data-path="' + escAttr(e.path) + '" title="打包下载" aria-label="打包下载">' + icon('archive') + '</button>'
        : '<button class="icon-btn" type="button" data-act="home-reveal" data-share="' + escAttr(e.shareId) + '" data-path="' + escAttr(e.path) + '" title="打开所在文件夹" aria-label="打开所在文件夹">' + icon('folder') + '</button>' +
          '<button class="icon-btn" type="button" data-act="home-download" data-share="' + escAttr(e.shareId) + '" data-path="' + escAttr(e.path) + '" title="下载" aria-label="下载">' + icon('download') + '</button>') +
      '</div></div>'
    );
  }

  function paintHomeSearch(err) {
    const host = document.getElementById('home-body');
    if (!host) return;
    if (state.searchLoading) {
      host.innerHTML = state.homeResults.length
        ? '<div class="search-sum muted">搜索中…</div>' + state.homeResults.map(homeSearchRowHtml).join('')
        : skeletonRows();
      return;
    }
    if (err) {
      const net = isNetError(err);
      host.innerHTML = stateBox('search', '搜索失败', err.message, false,
        (net ? retryNoteHtml() : '') + '<button class="btn" data-act="home-search-retry">重试</button>');
      if (net) {
        scheduleAutoRetry(function () {
          doHomeSearch(state.query.trim(), true);
        });
      }
      return;
    }
    const n = state.homeResults.length;
    const skipped = state.homeSkipped.length ? ' · 需要密码未搜索：' + state.homeSkipped.join('、') : '';
    const head = '<div class="search-sum muted">共 ' + n + ' 条结果' + esc(skipped) + '</div>';
    host.innerHTML = head + (n
      ? listHeadHtml() + state.homeResults.map(homeSearchRowHtml).join('')
      : stateBox('search', '没有找到相关文件', '换个关键词试试：空格分开多个词表示同时包含，支持 * ? 通配符，或以 regex: 开头使用正则。'));
  }

  async function doHomeSearch(keyword, force) {
    stopAutoRetryTimer();
    const q = (keyword !== undefined ? keyword : state.query).trim();
    if (!q) return;
    state.query = keyword !== undefined ? keyword : state.query;
    state.searchLoading = true;
    const seq = ++searchSeq;
    paintHomeSearch();
    try {
      const info = await ensureInfo(force === true);
      if (seq !== searchSeq) return;
      const skipped = [];
      const groups = await Promise.all((info.shares || []).map(async function (s) {
        const token = getToken(s.id);
        if (s.hasPassword && !token) {
          skipped.push(s.name);
          return [];
        }
        const data = await request('/api/search', { params: { share: s.id, token: token, q: q } });
        return (data.entries || []).map(function (e) {
          return { name: e.name, path: e.path, isDir: e.isDir, size: e.size, modified: e.modified, shareId: s.id, shareName: s.name };
        });
      }));
      if (seq !== searchSeq) return;
      const results = [];
      groups.forEach(function (g) {
        results.push.apply(results, g);
      });
      state.searchLoading = false;
      state.homeResults = results;
      state.homeSkipped = skipped.sort();
      paintHomeSearch();
    } catch (e) {
      if (seq !== searchSeq) return;
      state.searchLoading = false;
      if (e.code === 'AUTH_REQUIRED' && userToken) {
        sessionExpired();
        return;
      }
      paintHomeSearch(e);
    }
  }

  function findHomeEntry(target) {
    return state.homeResults.find(function (x) {
      return x.shareId === target.dataset.share && x.path === target.dataset.path;
    });
  }

  // ---------- 断线自动重试 ----------
  function stopAutoRetryTimer() {
    if (autoRetryTimer) {
      window.clearInterval(autoRetryTimer);
      autoRetryTimer = 0;
    }
  }

  function resetAutoRetry() {
    stopAutoRetryTimer();
    autoRetryAttempts = 0;
  }

  function retryNoteHtml() {
    return '<div class="state-sub" id="retry-note">' +
      (autoRetryAttempts >= 12 ? '自动重试已暂停，点「重试」继续' : '连接断开，5 秒后自动重试') +
      '</div>';
  }

  function updateRetryNote() {
    const el = document.getElementById('retry-note');
    if (!el) return;
    el.textContent = autoRetryLeft + ' 秒后自动重试';
  }

  function scheduleAutoRetry(task) {
    stopAutoRetryTimer();
    if (autoRetryAttempts >= 12) return;
    autoRetryLeft = 5;
    autoRetryTimer = window.setInterval(function () {
      if (document.hidden) return;
      autoRetryLeft -= 1;
      if (autoRetryLeft > 0) {
        updateRetryNote();
        return;
      }
      stopAutoRetryTimer();
      autoRetryAttempts += 1;
      task();
    }, 1000);
  }

  function isNetError(e) {
    return !!e && (e.code === 'NETWORK' || e.code === 'TIMEOUT' || e.code === 'HTTP_502' || e.code === 'HTTP_503' || e.code === 'HTTP_504');
  }

  // ---------- 下载 ----------
  function downloadUrl(shareId, rel) {
    return apiUrl('/api/download', { share: shareId, path: rel, token: authToken(shareId) });
  }

  // 下载先发 1 字节 Range 探测：密码失效、文件被移走时给出提示，
  // 而不是让浏览器把错误 JSON 当文件打开/保存。
  async function beginFileDownload(rel, name, shareId) {
    const sid = shareId || (state.share && state.share.id);
    if (!sid) return;
    const key = sid + '|' + rel;
    const now = Date.now();
    if (key === lastDownloadKey && now - lastDownloadAt < 1000) return;
    lastDownloadKey = key;
    lastDownloadAt = now;
    const url = downloadUrl(sid, rel);
    try {
      const res = await fetch(url, { headers: { Range: 'bytes=0-0', 'x-download-probe': '1' }, cache: 'no-store' });
      if (res.status === 401) {
        if (userToken) {
          sessionExpired();
          return;
        }
        setToken(sid, '');
        toast('验证已失效，请重新输入密码', 'bad');
        if (state.share) render();
        else if (isSearching()) doHomeSearch(state.query.trim(), true);
        return;
      }
      if (res.status === 404) {
        toast('文件不存在，可能已被移动或删除', 'bad');
        return;
      }
      if (!res.ok && res.status !== 206 && res.status !== 416) {
        let message = '下载失败（' + res.status + '）';
        try {
          const data = await res.json();
          if (data && data.message) message = data.message;
        } catch (_) {}
        toast(message, 'bad');
        return;
      }
    } catch (_) {
      toast('网络连接失败，请检查网络后重试', 'bad');
      return;
    }
    startDownload(url, name);
  }

  // ---------- 渲染片段 ----------
  function wrap(html) {
    return '<div class="page">' + html + '</div>';
  }

  function pageHead(title, sub, actions) {
    return (
      '<header class="page-head"><div class="head-text"><h1>' + esc(title) + '</h1>' +
      (sub ? '<p class="sub">' + esc(sub) + '</p>' : '') +
      '</div><div class="head-actions">' + (actions || '') + '</div></header>'
    );
  }

  function stateBox(iconName, title, sub, retry, extra) {
    return (
      '<div class="state"><div class="state-ico">' + icon(iconName) + '</div>' +
      '<div class="state-title">' + esc(title) + '</div>' +
      (sub ? '<div class="state-sub">' + esc(sub) + '</div>' : '') +
      (extra || '') +
      (retry ? '<button class="btn" data-act="retry">重试</button>' : '') +
      '</div>'
    );
  }

  function shareCard(s) {
    return (
      '<button class="share-card" data-act="open-share" data-id="' + escAttr(s.id) + '">' +
      '<span class="share-tile">' + icon('folder') + '</span>' +
      '<span class="share-body"><span class="share-name" title="' + escAttr(s.name) + '">' + esc(s.name) + '</span>' +
      '<span class="share-chips"><span class="chip ' + (s.writable ? 'chip-ok' : 'chip-warn') + '">' + (s.writable ? '可写' : '只读') + '</span>' +
      (s.hasPassword ? '<span class="chip">密码访问</span>' : '') +
      '</span></span><span class="share-go">' + icon('chevron') + '</span></button>'
    );
  }

  function skeletonRows(n) {
    let html = '';
    for (let i = 0; i < (n || 6); i += 1) html += '<div class="sk-row"></div>';
    return html;
  }

  function skeletonCards(n) {
    let html = '<div class="share-grid">';
    for (let i = 0; i < (n || 3); i += 1) html += '<div class="sk-card"></div>';
    return html + '</div>';
  }

  function browseHeadHtml(share, path, count) {
    const segs = path ? path.split('/').filter(Boolean) : [];
    let acc = '';
    const crumbs = ['<button class="crumb ' + (segs.length ? '' : 'current') + '" data-act="crumb" data-path="">' + esc(share.name) + '</button>'];
    segs.forEach((seg, i) => {
      acc = acc ? acc + '/' + seg : seg;
      crumbs.push('<span class="sep">/</span>');
      crumbs.push('<button class="crumb ' + (i === segs.length - 1 ? 'current' : '') + '" data-act="crumb" data-path="' + escAttr(acc) + '">' + esc(seg) + '</button>');
    });
    const selectBtn = '<button class="icon-btn' + (state.selectMode ? ' is-active' : '') + '" data-act="select" title="多选" aria-label="多选">' + icon('select') + '</button>';
    const refreshBtn = '<button class="icon-btn" data-act="refresh" title="刷新" aria-label="刷新">' + icon('refresh') + '</button>';
    const helpBtn = '<button class="icon-btn" data-act="help" title="使用说明" aria-label="使用说明">' + icon('help') + '</button>';
    const writeBtns = share.writable
      ? '<button class="btn btn-sm" data-act="mkdir">' + icon('folderPlus') + '新建文件夹</button>' +
        '<button class="btn btn-sm btn-primary" data-act="upload">' + icon('upload') + '上传文件</button>' +
        '<button class="btn btn-sm" data-act="upload-dir">' + icon('folderUp') + '上传文件夹</button>'
      : '';
    const countText = count === null || count === undefined ? '读取中…' : count + ' 项';
    const showBack = !state.info || !state.info.shares || state.info.shares.length !== 1;
    return (
      '<header class="page-head browse-head"><div class="crumb-row">' +
      (showBack ? '<button class="icon-btn" data-act="back" aria-label="返回共享列表" title="返回共享列表">' + icon('back') + '</button>' : '') +
      '<nav class="crumbs">' + crumbs.join('') + '</nav>' +
      '<span class="chip ' + (share.writable ? 'chip-ok' : 'chip-warn') + '">' + (share.writable ? '可写' : '只读') + '</span>' +
      (share.hasPassword ? '<span class="chip">密码访问</span>' : '') +
      '<div class="head-tools"><span class="muted" id="count-text">' + esc(countText) + '</span>' + selectBtn + refreshBtn + helpBtn + writeBtns + '<span id="user-slot">' + userChipHtml() + '</span></div>' +
      '</div><div class="search-row">' + searchBoxHtml() + '</div></header>'
    );
  }

  function rowHtml(e) {
    const selected = state.selected.has(e.name);
    const meta = [e.modified, e.isDir ? '文件夹' : fmtSize(e.size)].filter(Boolean).join(' · ');
    return (
      '<div class="file-row ' + (selected ? 'sel' : '') + '" data-row="' + escAttr(e.name) + '">' +
      '<span class="cbox ' + (selected ? 'on' : '') + '">' + (selected ? icon('check') : '') + '</span>' +
      '<span class="file-ico ' + (e.isDir ? 'dir' : '') + '">' + icon(e.isDir ? 'folder' : 'file') + '</span>' +
      '<button class="file-main" data-act="open" data-name="' + escAttr(e.name) + '">' +
      '<span class="file-name" title="' + escAttr(e.name) + '">' + esc(e.name) + '</span>' +
      '<span class="file-meta">' + esc(meta) + '</span></button>' +
      '<span class="file-size">' + (e.isDir ? '—' : esc(fmtSize(e.size))) + '</span>' +
      '<span class="file-time">' + esc(e.modified || '') + '</span>' +
      '<div class="row-actions">' +
      '<button class="icon-btn" type="button" data-act="row-download" data-name="' + escAttr(e.name) + '" title="' + (e.isDir ? '打包下载' : '下载') + '" aria-label="' + (e.isDir ? '打包下载' : '下载') + '">' + icon(e.isDir ? 'archive' : 'download') + '</button>' +
      (state.share && state.share.writable
        ? '<button class="icon-btn" type="button" data-act="row-rename" data-name="' + escAttr(e.name) + '" title="重命名" aria-label="重命名">' + icon('pencil') + '</button>' +
          '<button class="icon-btn danger" type="button" data-act="row-delete" data-name="' + escAttr(e.name) + '" title="删除" aria-label="删除">' + icon('trash') + '</button>'
        : '') +
      '</div>' +
      '</div>'
    );
  }

  function listHeadHtml() {
    return (
      '<div class="list-head">' +
      '<span class="lh-main">名称</span>' +
      '<span class="lh-size">大小</span>' +
      '<span class="lh-time">修改时间</span>' +
      '</div>'
    );
  }

  function listContent(entries) {
    if (!entries.length) {
      const extra = state.share && state.share.writable
        ? '<div class="state-actions">' +
          '<button class="btn btn-primary" data-act="upload">' + icon('upload') + '上传文件</button>' +
          '<button class="btn" data-act="upload-dir">' + icon('folderUp') + '上传文件夹</button>' +
          '</div>'
        : '';
      return stateBox('folder', '这个文件夹是空的', state.share && state.share.writable ? '上传文件或整个文件夹，或到电脑上把文件放进这个共享目录。' : '共享目录里还没有文件。', false, extra);
    }
    return listHeadHtml() + entries.map(rowHtml).join('');
  }

  function paintBatchBar() {
    const host = document.getElementById('batch-bar');
    if (!host) return;
    if (!state.selectMode) {
      host.classList.add('hidden');
      host.innerHTML = '';
      return;
    }
    const n = state.selected.size;
    host.classList.remove('hidden');
    host.innerHTML =
      '<div class="batch-inner"><span class="batch-count">已选 ' + n + ' 项</span>' +
      '<button class="btn btn-sm btn-ghost" data-act="select-all">' +
      (n > 0 && n === state.entries.length ? '取消全选' : state.hasMore ? '全选已加载' : '全选') +
      '</button>' +
      '<button class="btn btn-sm" data-act="batch-zip"' + (n ? '' : ' disabled') + '>' + icon('archive') + '打包下载</button>' +
      '<button class="btn btn-sm btn-ghost" data-act="select-exit">取消</button></div>';
  }

  function updateSelectButton() {
    const btn = document.querySelector('[data-act="select"]');
    if (btn) btn.classList.toggle('is-active', state.selectMode);
  }

  function paintBrowse() {
    const share = state.share;
    content.innerHTML = wrap(
      browseHeadHtml(share, state.path, state.total) +
        '<div id="file-list" class="file-list ' + (state.selectMode ? 'selecting' : '') + '">' + listContent(state.entries) + '</div>' +
        '<div id="load-more" class="load-more"></div>' +
        '<div id="batch-bar" class="batch-bar hidden"></div>'
    );
    updateSelectButton();
    paintUserChip();
    paintBatchBar();
    updateLoadMore();
    document.title = '传输助手 · ' + share.name;
  }

  function updateLoadMore() {
    const host = document.getElementById('load-more');
    if (!host) return;
    if (isSearching()) return;
    const loaded = state.entries.length;
    if (!state.total) {
      host.innerHTML = '';
      return;
    }
    const foot = '<div class="list-foot">已加载 ' + loaded + ' / 共 ' + state.total + ' 项</div>';
    if (loaded >= state.total) {
      host.innerHTML = foot;
      return;
    }
    host.innerHTML =
      foot +
      '<button class="btn btn-sm" data-act="load-more"' + (state.loadingMore ? ' disabled' : '') + '>' +
      (state.loadingMore ? '加载中…' : '加载更多') +
      '</button>';
  }

  function paintRows() {
    const list = document.getElementById('file-list');
    if (!list) return;
    list.classList.toggle('selecting', state.selectMode);
    list.innerHTML = listContent(state.entries);
  }

  // ---------- 页面 ----------
  async function ensureInfo(force) {
    if (state.info && !force) return state.info;
    const info = await request('/api/info');
    state.info = info;
    currentUser = info.user || (userToken ? currentUser : null);
    return info;
  }

  // ---------- 登录 ----------
  function sessionExpired() {
    setUserToken('');
    currentUser = null;
    state.info = null;
    renderLogin('登录已失效，请重新输入密码');
  }

  function renderLogin(message) {
    stopAutoRetryTimer();
    resetSearchState();
    state.share = null;
    state.path = '';
    state.entries = [];
    state.selected.clear();
    state.selectMode = false;
    document.title = '传输助手 · 登录';
    content.innerHTML =
      '<div class="login-wrap"><form class="login-card" id="login-form" autocomplete="on">' +
      '<div class="login-logo">' + icon('lock') + '</div>' +
      '<div class="login-brand">' + esc((state.info && state.info.name) || '传输助手') + '</div>' +
      '<h1 class="login-title">需要登录</h1>' +
      '<p class="login-sub">输入管理员给你的账号。登录后只显示你有权限的目录。</p>' +
      '<div class="field"><label>用户名</label>' +
      '<input class="input" id="login-user" name="username" autocomplete="username" autocapitalize="off" autocorrect="off" placeholder="用户名" /></div>' +
      '<div class="field"><label>密码</label>' +
      '<input class="input" id="login-pass" name="password" type="password" autocomplete="current-password" placeholder="密码" /></div>' +
      '<div class="err" id="login-err">' + esc(message || '') + '</div>' +
      '<button class="btn btn-primary login-btn" type="submit" id="login-btn">登录</button>' +
      '</form></div>';

    const form = document.getElementById('login-form');
    const userInput = document.getElementById('login-user');
    const passInput = document.getElementById('login-pass');
    const errBox = document.getElementById('login-err');
    const btn = document.getElementById('login-btn');

    const submit = async function (ev) {
      if (ev) ev.preventDefault();
      const username = userInput.value.trim();
      const password = passInput.value;
      if (!username || !password) {
        errBox.textContent = '请输入用户名和密码';
        (username ? passInput : userInput).focus();
        return;
      }
      btn.disabled = true;
      btn.textContent = '登录中…';
      errBox.textContent = '';
      try {
        const res = await request('/api/login', { method: 'POST', json: { username: username, password: password } });
        setUserToken(res.token || '');
        currentUser = res.user || { name: username, username: username };
        state.info = null;
        toast('登录成功', 'ok');
        render();
      } catch (e) {
        errBox.textContent = e.message;
        btn.disabled = false;
        btn.textContent = '登录';
        passInput.select();
      }
    };

    form.addEventListener('submit', submit);
    (userInput.value ? passInput : userInput).focus();
  }

  async function doLogout() {
    const token = userToken;
    setUserToken('');
    currentUser = null;
    state.info = null;
    if (token) {
      try {
        await request('/api/logout', { method: 'POST', json: { token: token } });
      } catch (_) {}
    }
    navigateHome();
    render();
  }

  function userChipHtml() {
    if (!currentUser) return '';
    return (
      '<span class="chip chip-user" title="登录账号：' + escAttr(currentUser.username) + '">' +
      icon('user') + esc(currentUser.name) + '</span>' +
      '<button class="btn btn-sm btn-ghost" data-act="logout" title="退出登录">退出</button>'
    );
  }

  // 页头可能在拿到 /api/info 之前就画出来了，登录信息到位后再补进占位节点。
  function paintUserChip() {
    const html = userChipHtml();
    document.querySelectorAll('#user-slot').forEach(function (el) {
      el.innerHTML = html;
    });
  }

  async function renderHome() {
    stopAutoRetryTimer();
    resetSearchState();
    state.share = null;
    state.path = '';
    state.entries = [];
    state.selected.clear();
    state.selectMode = false;
    updateSelectButton();
    document.title = '传输助手 · 文件共享';
    const sub = '同一局域网里的手机、平板、电脑，都能在这个页面取文件';
    const seq = ++renderSeq;
    content.innerHTML = wrap(homeHeadHtml(sub) + '<div id="home-body">' + skeletonCards(3) + '</div>');
    try {
      const info = await ensureInfo(true);
      if (seq !== renderSeq) return;
      if (info.requireLogin) {
        renderLogin();
        return;
      }
      resetAutoRetry();
      if (info.shares.length === 1 && info.shares[0].exists !== false) {
        const target = '#/s/' + encodeURIComponent(info.shares[0].id);
        if (location.hash !== target) {
          location.hash = target;
          return;
        }
      }
      paintHomeList();
    } catch (e) {
      if (seq !== renderSeq) return;
      const net = isNetError(e);
      content.innerHTML = wrap(
        homeHeadHtml('') +
        '<div id="home-body">' +
        stateBox('globe', '连接不上共享服务', e.message + '。请确认电脑上的「传输助手」正在运行。', true, net ? retryNoteHtml() : '') +
        '</div>'
      );
      if (net) {
        scheduleAutoRetry(function () {
          renderHome();
        });
      }
    }
  }

  async function renderBrowse(route) {
    const resumeSearch = pendingSearchQuery;
    const resumeShare = pendingSearchShare;
    pendingSearchQuery = '';
    pendingSearchShare = '';
    resetSearchState();
    const seq = ++renderSeq;
    updateSelectButton();
    content.innerHTML = wrap(browseHeadHtml({ name: '文件', writable: false, hasPassword: false }, '', null) + skeletonRows());
    let info;
    try {
      info = await ensureInfo();
    } catch (e) {
      if (seq !== renderSeq) return;
      const net = isNetError(e);
      content.innerHTML = wrap(pageHead('文件', '') + stateBox('globe', '连接不上共享服务', e.message, true, net ? retryNoteHtml() : ''));
      if (net) {
        scheduleAutoRetry(function () {
          render();
        });
      }
      return;
    }
    if (info.requireLogin) {
      renderLogin();
      return;
    }
    const share = info.shares.find((s) => s.id === route.shareId);
    if (!share) {
      navigateHome();
      return;
    }
    const changed = !state.share || state.share.id !== share.id;
    state.share = share;
    state.path = route.path || '';
    if (changed) {
      state.selected.clear();
      state.selectMode = false;
    }
    if (share.hasPassword && !getToken(share.id)) {
      content.innerHTML = wrap(
        browseHeadHtml(share, '', 0) +
          stateBox('lock', '这个共享目录需要密码', '输入访问密码后才能查看和下载文件。', false, '<button class="btn btn-primary" data-act="ask-password">输入密码</button>')
      );
      document.title = '传输助手 · ' + share.name;
      askPassword(share);
      return;
    }
    await loadList(seq);
    if (resumeSearch && resumeShare === route.shareId && state.share && state.share.id === route.shareId) {
      const input = document.getElementById('search-input');
      if (input) {
        input.value = resumeSearch;
        const clearBtn = document.querySelector('.search-clear');
        if (clearBtn) clearBtn.classList.remove('hidden');
      }
      doSearch(resumeSearch);
    }
  }

  async function loadList(seq, silent) {
    stopAutoRetryTimer();
    const share = state.share;
    if (!share) return;
    state.total = 0;
    state.hasMore = false;
    state.loadingMore = false;
    if (!silent) content.innerHTML = wrap(browseHeadHtml(share, state.path, null) + skeletonRows());
    try {
      const data = await request('/api/list', {
        params: { share: share.id, path: state.path, token: getToken(share.id), offset: 0, limit: 500 },
      });
      if (seq !== renderSeq) return;
      resetAutoRetry();
      state.entries = data.entries || [];
      state.total = typeof data.total === 'number' ? data.total : state.entries.length;
      state.hasMore = state.entries.length < state.total;
      const names = new Set(state.entries.map((x) => x.name));
      Array.from(state.selected).forEach((name) => {
        if (!names.has(name)) state.selected.delete(name);
      });
      paintBrowse();
    } catch (e) {
      if (seq !== renderSeq) return;
      if (e.code === 'AUTH_REQUIRED') {
        if (userToken) {
          sessionExpired();
          return;
        }
        setToken(share.id, '');
        render();
        return;
      }
      if (e.code === 'NOT_FOUND') {
        toast(e.message, 'bad');
        state.info = null;
        navigateHome();
        return;
      }
      const net = isNetError(e);
      content.innerHTML = wrap(
        browseHeadHtml(share, state.path, 0) + stateBox('globe', '读取失败', e.message, true, net ? retryNoteHtml() : '')
      );
      if (net) {
        scheduleAutoRetry(function () {
          loadList(++renderSeq, true);
        });
      }
    }
  }

  async function loadMore() {
    if (!state.share || state.loadingMore || !state.hasMore) return;
    state.loadingMore = true;
    updateLoadMore();
    const share = state.share;
    const path = state.path;
    try {
      const data = await request('/api/list', {
        params: {
          share: share.id,
          path: path,
          token: getToken(share.id),
          offset: state.entries.length,
          limit: 500,
        },
      });
      if (!state.share || state.share.id !== share.id || state.path !== path || isSearching()) return;
      resetAutoRetry();
      state.entries = state.entries.concat(data.entries || []);
      state.total = typeof data.total === 'number' ? data.total : state.entries.length;
      state.hasMore = state.entries.length < state.total;
      paintRows();
      paintBatchBar();
    } catch (e) {
      toast(e.message, 'bad');
      if (isNetError(e)) {
        scheduleAutoRetry(loadMore);
      }
    } finally {
      state.loadingMore = false;
      updateLoadMore();
    }
  }

  async function refreshList() {
    if (!state.share) {
      state.info = null;
      await renderHome();
      return;
    }
    if (isSearching()) {
      await doSearch(state.query.trim());
      return;
    }
    await loadList(++renderSeq);
  }

  // ---------- 选择 ----------
  function toggleSelect(name) {
    if (state.selected.has(name)) state.selected.delete(name);
    else state.selected.add(name);
    paintRows();
    paintBatchBar();
  }

  function toggleSelectMode() {
    if (!state.share) {
      toast('先进入一个共享目录');
      return;
    }
    if (!state.selectMode && isSearching()) {
      toast('搜索时不能多选，先清空搜索');
      return;
    }
    state.selectMode = !state.selectMode;
    state.selected.clear();
    paintRows();
    paintBatchBar();
    updateSelectButton();
  }

  // ---------- 文件操作 ----------
  function canWrite() {
    if (!state.share) {
      toast('先进入一个共享目录');
      return false;
    }
    if (!state.share.writable) {
      toast('这个共享目录是只读的');
      return false;
    }
    return true;
  }

  function startDownload(href, filename) {
    const a = document.createElement('a');
    a.href = href;
    if (filename) a.download = filename;
    a.rel = 'noopener';
    document.body.appendChild(a);
    a.click();
    a.remove();
  }

  function downloadEntry(e) {
    if (!state.share) return;
    const rel = joinPath(state.path, e.name);
    if (e.isDir) {
      zipPaths([rel]);
    } else {
      beginFileDownload(rel, e.name);
    }
  }

  async function zipPaths(paths, shareId) {
    const sid = shareId || (state.share && state.share.id);
    if (!sid) return;
    if (paths.length > 500) {
      toast('一次最多打包 500 项，请分批选择', 'bad');
      return;
    }
    const guardKey = 'zip|' + sid + '|' + paths.join('|');
    const now = Date.now();
    if (guardKey === lastDownloadKey && now - lastDownloadAt < 1500) return;
    lastDownloadKey = guardKey;
    lastDownloadAt = now;
    const token = authToken(sid);
    try {
      // 清单走 POST，下载链接只带一个短 ticket，避免几百项路径把 URL 撑爆。
      const res = await request('/api/zip', {
        method: 'POST',
        json: { share: sid, token: token, paths: paths },
      });
      const href = apiUrl('/api/zip', {
        share: sid,
        ticket: res.ticket,
        token: token,
      });
      startDownload(href, '打包下载.zip');
      toast('正在打包，稍后浏览器会自动下载');
    } catch (e) {
      handleOpError(e);
    }
  }

  async function doMkdir() {
    if (!canWrite()) return;
    const name = await inputDialog({ title: '新建文件夹', label: '文件夹名称', placeholder: '例如：合同扫描件' });
    if (!name) return;
    try {
      await request('/api/mkdir', {
        method: 'POST',
        json: { share: state.share.id, token: getToken(state.share.id), path: state.path, name: name },
      });
      toast('已新建文件夹', 'ok');
      await refreshList();
    } catch (e) {
      handleOpError(e);
    }
  }

  async function doRename(name) {
    if (!canWrite()) return;
    const to = await inputDialog({ title: '重命名', label: '新名称', value: name, okText: '保存' });
    if (!to || to === name) return;
    try {
      await request('/api/rename', {
        method: 'POST',
        json: {
          share: state.share.id,
          token: getToken(state.share.id),
          path: state.path,
          from: name,
          to: to,
        },
      });
      toast('已重命名', 'ok');
      await refreshList();
    } catch (e) {
      handleOpError(e);
    }
  }

  async function doDelete(name) {
    if (!canWrite()) return;
    const ok = await confirmDialog({
      title: '删除',
      message: '确定删除「' + name + '」吗？删除后会移到 Windows 回收站，可以从回收站找回。',
      okText: '删除',
      danger: true,
    });
    if (!ok) return;
    try {
      const res = await request('/api/delete', {
        method: 'POST',
        json: {
          share: state.share.id,
          token: getToken(state.share.id),
          paths: [joinPath(state.path, name)],
        },
      });
      if (res.errors && res.errors.length) toast(res.errors[0], 'bad');
      else toast('已移入回收站', 'ok');
      await refreshList();
    } catch (e) {
      handleOpError(e);
    }
  }

  function handleOpError(e) {
    if (e.code === 'AUTH_REQUIRED') {
      if (userToken) {
        sessionExpired();
        return;
      }
      if (state.share) setToken(state.share.id, '');
      toast('验证已失效，请重新输入密码', 'bad');
      render();
      return;
    }
    toast(e.message, 'bad');
  }

  function pickUpload() {
    if (!canWrite()) return;
    fileInput.click();
  }

  function pickFolderUpload() {
    if (!canWrite()) return;
    const probe = document.createElement('input');
    if (!('webkitdirectory' in probe)) {
      toast('这个浏览器不支持选择文件夹', 'bad');
      return;
    }
    dirInput.click();
  }

  function uploadFiles(files, keepPaths) {
    if (!canWrite() || !files.length) return;

    const targetShare = state.share.id;
    const targetPath = state.path;
    const targetToken = authToken(targetShare);
    const MAX_FILES = 20;
    const MAX_BYTES = 256 * 1024 * 1024;
    const MAX_RETRY = 2;
    const batches = [];
    let batch = [];
    let batchBytes = 0;
    let totalBytes = 0;
    for (let i = 0; i < files.length; i += 1) {
      const file = files[i];
      const size = file.size || 0;
      totalBytes += size;
      if (batch.length && (batch.length >= MAX_FILES || batchBytes + size > MAX_BYTES)) {
        batches.push(batch);
        batch = [];
        batchBytes = 0;
      }
      batch.push(file);
      batchBytes += size;
    }
    if (batch.length) batches.push(batch);

    const card = document.createElement('div');
    card.className = 'upload-card';
    card.innerHTML =
      '<div class="upload-head"><div class="upload-title">正在上传 ' + files.length + ' 个文件' +
      (batches.length > 1 ? '（分 ' + batches.length + ' 批）' : '') +
      '</div><button class="upload-cancel" type="button">取消</button></div>' +
      '<div class="progress"><i></i></div><div class="upload-sub">0%</div>';
    document.body.appendChild(card);
    const bar = card.querySelector('.progress i');
    const sub = card.querySelector('.upload-sub');

    let uploadedBytes = 0;
    let savedCount = 0;
    let index = 0;
    let canceled = false;
    let currentXhr = null;
    let attempts = 0;

    const percent = (loaded) => {
      if (totalBytes > 0) {
        return Math.min(100, Math.round(((uploadedBytes + loaded) / totalBytes) * 100));
      }
      return Math.min(100, Math.round((index / Math.max(1, batches.length)) * 100));
    };

    const update = (loaded) => {
      const p = percent(loaded);
      bar.style.width = p + '%';
      const batchText = batches.length > 1 ? ' · 第 ' + Math.min(index + 1, batches.length) + '/' + batches.length + ' 批' : '';
      sub.textContent = p + '%' + batchText;
    };

    const finish = (message, kind, refresh) => {
      card.remove();
      toast(message, kind);
      if (refresh !== false) refreshList();
    };

    card.querySelector('.upload-cancel').addEventListener('click', function () {
      if (canceled) return;
      canceled = true;
      if (currentXhr) {
        try {
          currentXhr.abort();
        } catch (_) {}
        currentXhr = null;
      }
      finish(savedCount ? '已取消上传，已上传 ' + savedCount + ' 个文件' : '已取消上传', 'ok');
    });

    const done = () => {
      if (canceled) return;
      finish('已上传 ' + savedCount + ' 个文件', 'ok');
    };

    const fail = (message) => {
      if (canceled) return;
      if (savedCount) message += '，已上传 ' + savedCount + ' 个文件';
      finish(message, 'bad');
    };

    const sendNext = () => {
      if (canceled) return;
      if (index >= batches.length) {
        done();
        return;
      }
      const current = batches[index];
      const params = {
        share: targetShare,
        path: targetPath,
        token: targetToken,
      };
      if (keepPaths) params.mode = 'tree';
      const url = apiUrl('/api/upload', params);
      const fd = new FormData();
      let currentBytes = 0;
      for (let i = 0; i < current.length; i += 1) {
        const file = current[i];
        currentBytes += file.size || 0;
        if (keepPaths) fd.append('rel', file.webkitRelativePath || file.name);
        fd.append('name', file.name);
        fd.append('files', file, file.name);
      }

      attempts = 0;
      const send = () => {
        if (canceled) return;
        const xhr = new XMLHttpRequest();
        currentXhr = xhr;
        xhr.open('POST', url);
        xhr.upload.onprogress = function (ev) {
          if (ev.lengthComputable) update(ev.loaded);
        };
        xhr.onload = function () {
          if (currentXhr === xhr) currentXhr = null;
          if (canceled) return;
          if (xhr.status >= 200 && xhr.status < 300) {
            let count = current.length;
            try {
              const data = JSON.parse(xhr.responseText);
              if (data && data.saved) count = data.saved.length;
            } catch (_) {}
            savedCount += count;
            uploadedBytes += currentBytes;
            index += 1;
            update(0);
            sendNext();
            return;
          }
          let message = '上传失败（' + xhr.status + '）';
          let code = 'HTTP_' + xhr.status;
          try {
            const data = JSON.parse(xhr.responseText);
            if (data && data.message) message = data.message;
            if (data && data.code) code = data.code;
          } catch (_) {}
          if (code === 'AUTH_REQUIRED') {
            if (userToken) {
              sessionExpired();
              finish('登录已失效，请重新登录', 'bad', false);
              return;
            }
            setToken(targetShare, '');
            render();
            finish('验证已失效，请重新输入密码', 'bad', false);
            return;
          }
          if ((xhr.status === 0 || xhr.status >= 500) && attempts < MAX_RETRY) {
            attempts += 1;
            sub.textContent = '上传失败，' + attempts + ' 秒后自动重试…';
            window.setTimeout(send, attempts * 1000);
            return;
          }
          fail(message);
        };
        xhr.onerror = function () {
          if (currentXhr === xhr) currentXhr = null;
          if (canceled) return;
          if (attempts < MAX_RETRY) {
            attempts += 1;
            sub.textContent = '网络中断，' + attempts + ' 秒后自动重试…';
            window.setTimeout(send, attempts * 1000);
            return;
          }
          fail('上传中断，请检查网络后重试');
        };
        xhr.onabort = function () {
          if (currentXhr === xhr) currentXhr = null;
        };
        xhr.send(fd);
      };
      send();
    };

    update(0);
    sendNext();
  }

  // ---------- 弹层 ----------
  function modalShell(title, body, foot) {
    return (
      '<div class="overlay"><div class="dialog" role="dialog" aria-modal="true">' +
      '<div class="dialog-head"><span class="t">' + esc(title) + '</span>' +
      '<button class="icon-btn" data-close="1" aria-label="关闭">' + icon('x') + '</button></div>' +
      '<div class="dialog-body">' + body + '</div>' +
      '<div class="dialog-foot">' + foot + '</div></div></div>'
    );
  }

  function showModal(html) {
    const host = document.getElementById('modal-host');
    host.innerHTML = html;
    return host;
  }

  function bindClose(host, onClose) {
    const overlay = host.querySelector('.overlay');
    host.querySelectorAll('[data-close]').forEach((b) => b.addEventListener('click', onClose));
    if (overlay) {
      overlay.addEventListener('click', function (ev) {
        if (ev.target === overlay) onClose();
      });
    }
  }

  function closeModal() {
    document.getElementById('modal-host').innerHTML = '';
  }

  function inputDialog(opts) {
    return new Promise(function (resolve) {
      const host = showModal(
        modalShell(
          opts.title,
          '<div class="field"><label>' + esc(opts.label) + '</label>' +
            '<input class="input" id="dlg-input" value="' + escAttr(opts.value || '') + '" placeholder="' + escAttr(opts.placeholder || '') + '" autocomplete="off" /></div>' +
            '<div class="err" id="dlg-err"></div>',
          '<button class="btn" data-cancel="1">取消</button>' +
            '<button class="btn btn-primary" data-ok="1">' + esc(opts.okText || '确定') + '</button>'
        )
      );
      const input = host.querySelector('#dlg-input');
      const err = host.querySelector('#dlg-err');
      const done = function (value) {
        closeModal();
        resolve(value);
      };
      bindClose(host, function () {
        done(null);
      });
      host.querySelector('[data-cancel]').addEventListener('click', function () {
        done(null);
      });
      const submit = function () {
        const value = input.value.trim();
        if (!value) {
          err.textContent = '不能为空';
          input.focus();
          return;
        }
        done(value);
      };
      host.querySelector('[data-ok]').addEventListener('click', submit);
      input.addEventListener('keydown', function (ev) {
        if (ev.key === 'Enter') {
          ev.preventDefault();
          submit();
        }
      });
      input.focus();
      input.select();
    });
  }

  function confirmDialog(opts) {
    return new Promise(function (resolve) {
      const host = showModal(
        modalShell(
          opts.title,
          '<p class="hint">' + esc(opts.message) + '</p>',
          '<button class="btn" data-cancel="1">取消</button>' +
            '<button class="btn ' + (opts.danger ? 'btn-danger' : 'btn-primary') + '" data-ok="1">' + esc(opts.okText || '确定') + '</button>'
        )
      );
      const done = function (value) {
        closeModal();
        resolve(value);
      };
      bindClose(host, function () {
        done(false);
      });
      host.querySelector('[data-cancel]').addEventListener('click', function () {
        done(false);
      });
      host.querySelector('[data-ok]').addEventListener('click', function () {
        done(true);
      });
    });
  }

  function askPassword(share) {
    const host = showModal(
      modalShell(
        '需要访问密码',
        '<p class="hint">「' + esc(share.name) + '」设置了访问密码，输入后即可浏览和下载。</p>' +
          '<div class="field" style="margin-top:12px"><label>密码</label>' +
          '<input class="input" id="pw-input" type="password" autocomplete="current-password" placeholder="请输入密码" /></div>' +
          '<div class="err" id="pw-err"></div>',
        '<button class="btn" data-cancel="1">返回</button><button class="btn btn-primary" data-ok="1">进入</button>'
      )
    );
    const input = host.querySelector('#pw-input');
    const err = host.querySelector('#pw-err');
    const okBtn = host.querySelector('[data-ok]');
    const close = function (backHome) {
      closeModal();
      if (backHome) navigateHome();
    };
    bindClose(host, function () {
      close(true);
    });
    host.querySelector('[data-cancel]').addEventListener('click', function () {
      close(true);
    });
    const submit = async function () {
      const password = input.value;
      if (!password) {
        err.textContent = '请输入密码';
        return;
      }
      okBtn.disabled = true;
      okBtn.textContent = '验证中…';
      try {
        const res = await request('/api/auth', { method: 'POST', json: { share: share.id, password: password } });
        setToken(share.id, res.token || '');
        closeModal();
        render();
      } catch (e) {
        err.textContent = e.message;
        okBtn.disabled = false;
        okBtn.textContent = '进入';
        input.select();
      }
    };
    okBtn.addEventListener('click', submit);
    input.addEventListener('keydown', function (ev) {
      if (ev.key === 'Enter') {
        ev.preventDefault();
        submit();
      }
    });
    input.focus();
  }

  function showHelp() {
    const body =
      '<p class="hint">1. 在电脑上打开「传输助手」，把要分享的文件夹添加为共享目录。</p>' +
      '<p class="hint" style="margin-top:8px">2. 手机和电脑连同一个局域网（同一个 Wi-Fi 或路由器）。</p>' +
      '<p class="hint" style="margin-top:8px">3. 在浏览器打开电脑上显示的地址，例如 http://192.168.1.10:8080。</p>' +
      '<p class="hint" style="margin-top:8px">4. 可写目录支持上传、新建文件夹、重命名和删除；删除的文件会进 Windows 回收站。</p>' +
      '<p class="hint" style="margin-top:8px">5. 搜索框固定在顶部：共享目录首页会同时搜索所有共享（有密码的共享需要先进去解锁），进到某个共享后搜索该共享的全部文件。空格分开多个词表示同时包含，支持引号短语和 * ? 通配符；以 regex: 开头按正则表达式搜索，点结果直接打开文件夹或下载。</p>' +
      '<p class="hint" style="margin-top:8px">提示：Windows 第一次启动服务会弹防火墙提示，请勾选「专用网络」并允许访问。</p>' +
      '<p class="hint" style="margin-top:8px">仅供局域网使用，不要把端口直接暴露到公网。</p>';
    showModal(modalShell('使用说明', body, '<button class="btn btn-primary" data-act="help-ok">知道了</button>'));
  }

  function toast(message, kind) {
    const host = document.getElementById('toast-host');
    const el = document.createElement('div');
    el.className = 'toast' + (kind ? ' ' + kind : '');
    el.textContent = message;
    host.appendChild(el);
    window.setTimeout(function () {
      el.style.transition = 'opacity .2s, transform .2s';
      el.style.opacity = '0';
      el.style.transform = 'translateY(4px)';
      window.setTimeout(function () {
        el.remove();
      }, 220);
    }, 3000);
  }

  // ---------- 动作分发 ----------
  function handleAction(act, target) {
    switch (act) {
      case 'open-share':
        openShare(target.dataset.id);
        break;
      case 'back':
        navigateHome();
        break;
      case 'logout':
        doLogout();
        break;
      case 'crumb':
        navigateToPath(target.dataset.path || '');
        break;
      case 'refresh':
        refreshList();
        break;
      case 'select':
        toggleSelectMode();
        break;
      case 'help':
        showHelp();
        break;
      case 'reload-home':
        state.info = null;
        if (!state.share && isSearching()) doHomeSearch(state.query.trim(), true);
        else renderHome();
        break;
      case 'retry':
        resetAutoRetry();
        render();
        break;
      case 'open': {
        const entry = state.entries.find((x) => x.name === target.dataset.name);
        if (!entry) break;
        if (state.selectMode) toggleSelect(entry.name);
        else if (entry.isDir) navigateToPath(joinPath(state.path, entry.name));
        else beginFileDownload(joinPath(state.path, entry.name), entry.name);
        break;
      }
      case 'upload':
        pickUpload();
        break;
      case 'upload-dir':
        pickFolderUpload();
        break;
      case 'mkdir':
        doMkdir();
        break;
      case 'row-download': {
        const entry = state.entries.find((x) => x.name === target.dataset.name);
        if (entry) downloadEntry(entry);
        break;
      }
      case 'row-rename':
        doRename(target.dataset.name);
        break;
      case 'row-delete':
        doDelete(target.dataset.name);
        break;
      case 'ask-password':
        if (state.share) askPassword(state.share);
        break;
      case 'select-all':
        if (state.selected.size > 0 && state.selected.size === state.entries.length) state.selected.clear();
        else state.entries.forEach((e) => state.selected.add(e.name));
        paintRows();
        paintBatchBar();
        break;
      case 'select-exit':
        state.selectMode = false;
        state.selected.clear();
        paintRows();
        paintBatchBar();
        updateSelectButton();
        break;
      case 'batch-zip':
        if (!state.selected.size) break;
        zipPaths(Array.from(state.selected).map((n) => joinPath(state.path, n)));
        break;
      case 'load-more':
        loadMore();
        break;
      case 'search-clear': {
        const input = document.getElementById('search-input');
        if (input) input.value = '';
        onSearchInput('');
        if (input) input.focus();
        break;
      }
      case 'search-retry':
        resetAutoRetry();
        doSearch(state.query.trim());
        break;
      case 'search-open': {
        if (!state.share) break;
        const entry = state.searchEntries.find((x) => x.path === target.dataset.path);
        if (!entry) break;
        if (entry.isDir) navigateToPath(entry.path);
        else beginFileDownload(entry.path, entry.name);
        break;
      }
      case 'search-download': {
        if (!state.share) break;
        const entry = state.searchEntries.find((x) => x.path === target.dataset.path);
        if (!entry) break;
        if (entry.isDir) zipPaths([entry.path]);
        else beginFileDownload(entry.path, entry.name);
        break;
      }
      case 'search-reveal': {
        if (!state.share) break;
        const entry = state.searchEntries.find((x) => x.path === target.dataset.path);
        if (!entry) break;
        const slash = entry.path.lastIndexOf('/');
        navigateToPath(slash >= 0 ? entry.path.slice(0, slash) : '');
        break;
      }
      case 'home-search-retry':
        resetAutoRetry();
        doHomeSearch(state.query.trim(), true);
        break;
      case 'home-open': {
        const entry = findHomeEntry(target);
        if (!entry) break;
        if (entry.isDir) goToSharePath(entry.shareId, entry.path);
        else beginFileDownload(entry.path, entry.name, entry.shareId);
        break;
      }
      case 'home-download': {
        const entry = findHomeEntry(target);
        if (!entry) break;
        if (entry.isDir) zipPaths([entry.path], entry.shareId);
        else beginFileDownload(entry.path, entry.name, entry.shareId);
        break;
      }
      case 'home-reveal': {
        const entry = findHomeEntry(target);
        if (!entry) break;
        const slash = entry.path.lastIndexOf('/');
        goToSharePath(entry.shareId, slash >= 0 ? entry.path.slice(0, slash) : '');
        break;
      }
      case 'help-ok':
        closeModal();
        break;
      default:
        break;
    }
  }

  document.addEventListener(
    'click',
    function (ev) {
      if (!state.selectMode) return;
      const row = ev.target.closest('.file-row');
      if (!row) return;
      ev.preventDefault();
      ev.stopPropagation();
      toggleSelect(row.dataset.row);
    },
    true
  );

  document.addEventListener('click', function (ev) {
    const target = ev.target.closest('[data-act]');
    if (target) handleAction(target.dataset.act, target);
  });

  document.addEventListener('input', function (ev) {
    if (!ev.target || ev.target.id !== 'search-input') return;
    if (composingSearch) return;
    onSearchInput(ev.target.value);
  });

  document.addEventListener('compositionstart', function (ev) {
    if (ev.target && ev.target.id === 'search-input') composingSearch = true;
  });

  document.addEventListener('compositionend', function (ev) {
    if (!ev.target || ev.target.id !== 'search-input') return;
    composingSearch = false;
    onSearchInput(ev.target.value);
  });

  document.addEventListener('keydown', function (ev) {
    if (!ev.target || ev.target.id !== 'search-input') return;
    if (ev.key === 'Enter') {
      ev.preventDefault();
      if (searchTimer) {
        window.clearTimeout(searchTimer);
        searchTimer = 0;
      }
      doSearch(state.query.trim());
    } else if (ev.key === 'Escape') {
      ev.preventDefault();
      ev.target.value = '';
      onSearchInput('');
    }
  });

  fileInput.addEventListener('change', function () {
    const files = Array.prototype.slice.call(fileInput.files || []);
    fileInput.value = '';
    if (files.length) uploadFiles(files);
  });

  if (dirInput) {
    dirInput.addEventListener('change', function () {
      const files = Array.prototype.slice.call(dirInput.files || []);
      dirInput.value = '';
      if (files.length) uploadFiles(files, true);
    });
  }

  document.addEventListener('keydown', function (ev) {
    if (ev.key !== 'Escape') return;
    const modal = document.querySelector('#modal-host .overlay');
    if (modal) closeModal();
  });

  // 切回标签页或网络恢复时静默刷新，避免看到过期列表
  function silentRefresh() {
    if (document.hidden) return;
    if (document.querySelector('#modal-host .overlay')) return;
    if (document.querySelector('.upload-card')) return;
    if (document.getElementById('login-form')) return;
    if (state.info && state.info.requireLogin) return;
    const active = document.activeElement;
    if (active && active.id === 'search-input') return;
    if (!state.share) {
      if (isSearching()) doHomeSearch(state.query.trim(), true);
      return;
    }
    if (state.share.hasPassword && !getToken(state.share.id)) return;
    if (isSearching()) doSearch(state.query.trim());
    else loadList(++renderSeq, true);
  }
  document.addEventListener('visibilitychange', silentRefresh);
  window.addEventListener('online', silentRefresh);

  window.addEventListener('beforeunload', function (ev) {
    if (!document.querySelector('.upload-card')) return;
    ev.preventDefault();
    ev.returnValue = '正在上传文件，离开页面会中断上传。';
    return ev.returnValue;
  });

  function render() {
    const route = parseRoute();
    if (route.view === 'browse') renderBrowse(route);
    else renderHome();
  }

  window.addEventListener('hashchange', function () {
    resetAutoRetry();
    render();
  });
  render();
})();
