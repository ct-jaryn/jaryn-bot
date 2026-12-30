window.BzVaultMemoryView = (() => {
  const { $, toast, api, clearNode, mk } = window.BzApi;

  function bindActions(onRefresh) {
    $('btnSaveVault').onclick = async () => {
      try {
        const splitCsv = (s) => s.split(',').map(x => x.trim()).filter(Boolean);
        await api('POST', '/api/vault', {
          alias: $('vAlias').value,
          secret: $('vSecret').value,
          allowed_domains: splitCsv($('vDomains').value),
          allowed_apps: splitCsv($('vApps').value)
        });
        $('vAlias').value = '';
        $('vSecret').value = '';
        toast('凭据已加密保存至本地 Vault');
        onRefresh();
      } catch (err) { toast(err.message, true); }
    };
    $('btnAddPolicy').onclick = async () => {
      try {
        await api('POST', '/api/policies', {
          effect: $('pEffect').value,
          tool_pattern: $('pTool').value,
          target_prefix: $('pPrefix').value,
          note: $('pNote').value
        });
        $('pTool').value = '';
        $('pPrefix').value = '';
        $('pNote').value = '';
        toast('策略规则已生效');
        onRefresh();
      } catch (err) { toast(err.message, true); }
    };
    $('btnSearchMem').onclick = onRefresh;
    $('btnRefreshEvents').onclick = onRefresh;
  }

  async function render() {
    const vt = await api('GET', '/api/vault');
    const vl = $('vaultList');
    clearNode(vl);
    if (!vt.items.length) vl.appendChild(mk('small', '', 'Vault 为空。'));
    vt.items.forEach(v => {
      const box = mk('div', 'list-item');
      const row = mk('div', 'row');
      row.appendChild(mk('strong', '', v.alias + ' (' + v.kind + ')'));
      const del = mk('button', 'danger', '删除');
      del.onclick = async () => {
        try {
          await api('POST', '/api/vault/remove', { alias: v.alias });
          toast('已删除凭据 ' + v.alias);
          render();
        } catch (err) { toast(err.message, true); }
      };
      row.appendChild(del);
      box.appendChild(row);
      box.appendChild(mk('div', '', '允许域名：' + (v.allowed_domains.join(', ') || '-') + ' | 允许应用：' + (v.allowed_apps.join(', ') || '-')));
      vl.appendChild(box);
    });

    const pol = await api('GET', '/api/policies');
    const pl = $('policyList');
    clearNode(pl);
    pol.items.forEach(p => {
      const box = mk('div', 'list-item');
      const row = mk('div', 'row');
      row.appendChild(mk('strong', '', p.effect.toUpperCase() + ' · ' + (p.tool_pattern || '*') + ' ' + (p.target_prefix || '')));
      const del = mk('button', 'sec', '删除');
      del.onclick = async () => {
        try {
          await api('POST', '/api/policies/delete', { rule_id: p.id });
          toast('已删除策略规则 #' + p.id);
          render();
        } catch (err) { toast(err.message, true); }
      };
      row.appendChild(del);
      box.appendChild(row);
      box.appendChild(mk('small', '', p.note || ''));
      pl.appendChild(box);
    });

    const mem = await api('GET', '/api/memory?q=' + encodeURIComponent($('memQuery').value || ''));
    const ml = $('memList');
    clearNode(ml);
    mem.items.forEach(m => {
      const box = mk('div', 'list-item');
      const row = mk('div', 'row');
      row.appendChild(mk('strong', '', (m.pinned ? '[置顶] ' : '') + '[' + m.scope + '] ' + m.key));
      const pbtn = mk('button', 'sec', m.pinned ? '取消置顶' : '置顶');
      pbtn.onclick = async () => {
        await api('POST', '/api/memory/pin', { id: m.id, pinned: !m.pinned });
        toast('已更新置顶状态');
        render();
      };
      const fbtn = mk('button', 'danger', '遗忘');
      fbtn.onclick = async () => {
        await api('POST', '/api/memory/forget', { id: m.id });
        toast('已遗忘记忆 #' + m.id);
        render();
      };
      row.appendChild(pbtn);
      row.appendChild(fbtn);
      box.appendChild(row);
      box.appendChild(mk('div', '', m.content));
      ml.appendChild(box);
    });

    const epBox = $('episodeList');
    if (epBox) {
      const eps = await api('GET', '/api/memory/episodes?q=' + encodeURIComponent($('memQuery').value || ''));
      clearNode(epBox);
      if (!eps.items.length) epBox.appendChild(mk('small', '', '暂无情景记录。'));
      eps.items.slice(0, 15).forEach(ep => {
        const box = mk('div', 'list-item');
        box.appendChild(mk('strong', '', '[' + (ep.app_or_domain || 'desktop') + ' · ' + ep.outcome + '] ' + ep.what_done));
        box.appendChild(mk('small', '', '见：' + ep.what_seen));
        epBox.appendChild(box);
      });
    }

    const sk = await api('GET', '/api/skills');
    const skl = $('skillList');
    clearNode(skl);
    skl.appendChild(mk('strong', '', '已沉淀技能 SOP (' + sk.items.length + ')'));
    sk.items.forEach(s => {
      const box = mk('div', 'list-item');
      box.appendChild(mk('strong', '', s.name + ' [' + s.category + ']'));
      box.appendChild(mk('small', '', (s.steps || []).join(' → ')));
      skl.appendChild(box);
    });

    const ss = await api('GET', '/api/sessions');
    const ssl = $('sessionList');
    clearNode(ssl);
    ssl.appendChild(mk('strong', '', '活跃百智桌面会话 (' + ss.items.length + ')'));
    if (!ss.items.length) ssl.appendChild(mk('div', '', '暂无活跃登记会话。'));
    ss.items.forEach(s => {
      const box = mk('div', 'list-item');
      const row = mk('div', 'row');
      row.appendChild(mk('span', '', s.session_id + ' · 任务 ' + s.task_id));
      const ab = mk('button', 'sec', '归档');
      ab.onclick = async () => {
        await api('POST', '/api/sessions/archive', { session_id: s.session_id });
        toast('已归档会话 ' + s.session_id);
        render();
      };
      row.appendChild(ab);
      box.appendChild(row);
      ssl.appendChild(box);
    });

    const ev = await api('GET', '/api/events');
    const el = $('eventList');
    clearNode(el);
    ev.items.slice(0, 40).forEach(e => {
      const box = mk('div', 'list-item');
      box.appendChild(mk('strong', '', '#' + e.seq + ' ' + e.kind + ' (' + e.actor + ')'));
      box.appendChild(mk('small', '', ' ' + e.at_text + ' · ' + JSON.stringify(e.detail)));
      el.appendChild(box);
    });
  }

  return { bindActions, render };
})();
