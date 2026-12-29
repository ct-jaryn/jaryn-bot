window.BzGovernanceView = (() => {
  const { $, toast, api, loadAuthImage, clearNode, mk } = window.BzApi;

  function renderHitlBanner(openTakeover, onRefresh) {
    const banner = $('hitlBanner');
    if (!openTakeover) {
      banner.dataset.takeoverId = '';
      clearNode(banner);
      banner.classList.add('hidden');
      return;
    }
    if (banner.dataset.takeoverId === openTakeover.id && !banner.classList.contains('hidden')) {
      return;
    }
    banner.dataset.takeoverId = openTakeover.id;
    clearNode(banner);
    banner.classList.remove('hidden');
    banner.appendChild(mk('h2', '', '⚠️ 需要人工桌面接管（键鼠已安全冻结）'));
    banner.appendChild(mk('div', '', '工单 ' + openTakeover.id + ' · 类型：' + openTakeover.reason_kind + ' · ' + openTakeover.summary));
    if (openTakeover.screenshot_path) {
      const file = openTakeover.screenshot_path.split(/[\\/]/).pop();
      if (file && file.endsWith('.png')) {
        const img = mk('img', 'hitl-shot');
        img.alt = '人工接管现场截图';
        banner.appendChild(img);
        loadAuthImage(img, '/api/desktop/screenshot?file=' + encodeURIComponent(file) + '&t=' + Date.now());
      }
    }
    const inp = mk('input');
    inp.placeholder = '完成桌面人机验证 / 扫码登录 / 支付后，可填写备注（可选）';
    const btn = mk('button', 'warn', '我已在桌面完成验证，解除锁定并恢复任务');
    btn.onclick = async () => {
      try {
        await api('POST', '/api/takeovers/resolve', {
          takeover_id: openTakeover.id,
          human_note: inp.value || '人类已完成桌面验证'
        });
        banner.dataset.takeoverId = '';
        toast('已解除 Human-Lock 接管锁，任务恢复就绪');
        onRefresh();
      } catch (err) { toast(err.message, true); }
    };
    banner.appendChild(inp);
    banner.appendChild(btn);
  }

  async function render(onRefresh) {
    const appr = await api('GET', '/api/approvals');
    const al = $('approvalList');
    clearNode(al);
    if (!appr.items.length) al.appendChild(mk('small', '', '暂无审批记录。'));
    appr.items.forEach(a => {
      const box = mk('div', 'list-item');
      box.appendChild(mk('strong', '', a.tool + ' · 目标：' + (a.target || '-') + ' [' + a.status + ']'));
      box.appendChild(mk('div', '', a.reason));
      box.appendChild(mk('small', '', a.created_text + ' · 任务 ' + (a.task_id || '-')));
      if (a.status === 'pending') {
        const bar = mk('div', 'row gap-top');
        [['批准一次', 'once', true], ['本任务批准', 'session', true], ['拒绝', 'once', false]].forEach(([lbl, sc, ok]) => {
          const b = mk('button', ok ? '' : 'danger', lbl);
          b.onclick = async () => {
            await api('POST', '/api/approvals/resolve', { approval_id: a.id, approve: ok, scope: sc, note: lbl });
            toast('审批已处理：' + lbl);
            onRefresh();
          };
          bar.appendChild(b);
        });
        box.appendChild(bar);
      }
      al.appendChild(box);
    });

    const tks = await api('GET', '/api/takeovers');
    const tkl = $('takeoverList');
    clearNode(tkl);
    if (!tks.items.length) tkl.appendChild(mk('small', '', '暂无接管记录。'));
    tks.items.forEach(tk => {
      const box = mk('div', 'list-item');
      box.appendChild(mk('strong', '', tk.reason_kind + ' [' + tk.status + '] · ' + tk.id));
      box.appendChild(mk('div', '', tk.summary));
      box.appendChild(mk('small', '', tk.created_text + (tk.human_note ? ' · 人类备注：' + tk.human_note : '')));
      tkl.appendChild(box);
    });
  }

  return { renderHitlBanner, render };
})();
