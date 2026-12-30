(() => {
  const { $, toast, api, setToken, clearNode, mk } = window.BzApi;

  async function loadBaizhi() {
    try {
      const res = await api('GET', '/api/baizhi/connect');
      $('bzDot').className = 'dot ' + (res.connected ? 'ok' : 'err');
      $('bzText').textContent = res.connected ? '百智办公已连接' : '百智办公未连接（可执行 bz-emp doctor）';
      const sel = $('tProject');
      clearNode(sel);
      sel.appendChild(mk('option', '', 'CLI 独立模式 / 自动探测')).value = '';
      const arr = Array.isArray(res.projects) ? res.projects : (res.projects && res.projects.projects) || [];
      arr.forEach(p => {
        const opt = mk('option', '', (p.name || p.id) + ' (' + (p.cwd || '') + ')');
        opt.value = p.id || '';
        sel.appendChild(opt);
      });
    } catch {
      $('bzDot').className = 'dot err';
      $('bzText').textContent = '百智连接探测异常';
    }
  }

  async function refreshAll(silent) {
    try {
      const ov = await api('GET', '/api/overview');
      $('backendPill').textContent = '桌面驱动：' + ov.desktop_backend +
        (ov.human_lock_active ? ' [键鼠已锁定-待人工接管]' : '');
      window.BzGovernanceView.renderHitlBanner(ov.open_takeover, refreshAll);
      await window.BzTasksView.render(refreshAll);
      await window.BzBrainInputView.render();
      await window.BzGovernanceView.render(refreshAll);
      await window.BzDesktopView.refreshWindows();
      await window.BzVaultMemoryView.render();
    } catch (err) {
      if (!silent) toast(err.message, true);
    }
  }

  if ($('btnSaveToken')) {
    $('btnSaveToken').onclick = () => {
      setToken($('apiTokenInput').value);
      $('apiTokenInput').value = '';
      loadBaizhi();
      refreshAll(false);
    };
  }

  document.querySelectorAll('nav button').forEach(btn => {
    btn.onclick = () => {
      document.querySelectorAll('nav button').forEach(b => b.classList.remove('active'));
      btn.classList.add('active');
      const target = btn.dataset.tab;
      ['tasks', 'brain', 'approvals', 'desktop', 'vault', 'memory', 'events'].forEach(t => {
        $('tab-' + t).classList.toggle('hidden', t !== target);
      });
      refreshAll(false);
    };
  });

  window.BzTasksView.bindActions(() => refreshAll(false));
  window.BzBrainInputView.bindActions(() => refreshAll(false));
  window.BzDesktopView.bindActions();
  window.BzVaultMemoryView.bindActions(() => refreshAll(false));
  loadBaizhi();
  refreshAll(false);

  // 每 8 秒温和轮询后台状态（人工接管横幅与审批实时弹出；用户正在输入或切后台时自动避让）
  setInterval(() => {
    const tag = document.activeElement ? document.activeElement.tagName : '';
    if (document.hidden || tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return;
    refreshAll(true);
  }, 8000);
})();
