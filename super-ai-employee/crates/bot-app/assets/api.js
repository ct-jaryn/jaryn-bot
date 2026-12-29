window.BzApi = (() => {
  const $ = (id) => document.getElementById(id);
  const TOKEN_KEY = 'bz_emp_api_token';

  function getToken() {
    try { return sessionStorage.getItem(TOKEN_KEY) || ''; } catch { return ''; }
  }
  function setToken(tok) {
    try {
      const clean = (tok || '').trim();
      if (clean) sessionStorage.setItem(TOKEN_KEY, clean);
      else sessionStorage.removeItem(TOKEN_KEY);
    } catch {}
  }
  function authHeaders() {
    const headers = { 'X-BZ-EMP': 'console' };
    const tok = getToken();
    if (tok) headers['Authorization'] = 'Bearer ' + tok;
    return headers;
  }
  function toast(msg, isErr) {
    const el = $('toast');
    el.textContent = msg;
    el.className = isErr ? 'err' : '';
  }
  async function api(method, url, body) {
    const headers = authHeaders();
    const opt = { method, headers };
    if (body !== undefined) {
      headers['Content-Type'] = 'application/json';
      opt.body = JSON.stringify(body);
    }
    const r = await fetch(url, opt);
    const data = await r.json();
    if (r.status === 401 && $('tokenBar')) $('tokenBar').classList.remove('hidden');
    if (!r.ok) throw new Error(data.error || ('HTTP ' + r.status));
    if ($('tokenBar')) $('tokenBar').classList.add('hidden');
    return data;
  }
  async function loadAuthImage(imgEl, url) {
    const r = await fetch(url, { headers: authHeaders() });
    if (!r.ok) return;
    const blob = await r.blob();
    if (imgEl.dataset.blobUrl) URL.revokeObjectURL(imgEl.dataset.blobUrl);
    const objUrl = URL.createObjectURL(blob);
    imgEl.dataset.blobUrl = objUrl;
    imgEl.src = objUrl;
  }
  function clearNode(el) {
    while (el.firstChild) el.removeChild(el.firstChild);
  }
  function mk(tag, cls, text) {
    const n = document.createElement(tag);
    if (cls) n.className = cls;
    if (text !== undefined) n.textContent = text;
    return n;
  }
  return { $, toast, api, setToken, loadAuthImage, clearNode, mk };
})();
