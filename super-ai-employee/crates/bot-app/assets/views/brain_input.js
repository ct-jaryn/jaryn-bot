window.BzBrainInputView = (() => {
  const { $, toast, api, clearNode, mk } = window.BzApi;

  function bindActions(onRefresh) {
    if ($('btnSaveBrain')) {
      $('btnSaveBrain').onclick = async () => {
        try {
          await api('POST', '/api/brain/config', {
            mode: $('brainMode').value,
            base_url: $('brainBaseUrl').value,
            model: $('brainModel').value,
            mcp_inline_image: $('brainInlineImg').checked
          });
          toast('双脑配置已更新（API Key 仍仅由环境变量托管）');
          onRefresh();
        } catch (err) { toast(err.message, true); }
      };
    }
    if ($('btnSaveInput')) {
      $('btnSaveInput').onclick = async () => {
        try {
          await api('POST', '/api/input/profile', {
            profile: $('inputProfile').value,
            backend: $('inputBackendPref').value
          });
          toast('拟人动力学档位已切换并落盘');
          onRefresh();
        } catch (err) { toast(err.message, true); }
      };
    }
    if ($('btnRunGc')) {
      $('btnRunGc').onclick = async () => {
        try {
          const r = await api('POST', '/api/maintenance/gc', {});
          toast('GC 完成：清理截图 ' + r.screenshots_removed + ' 张，回收 ' + r.total_reclaimed_bytes + ' B');
          onRefresh();
        } catch (err) { toast(err.message, true); }
      };
    }
  }

  async function render() {
    try {
      const br = await api('GET', '/api/brain/status');
      const box = $('brainStatusBox');
      if (box) {
        clearNode(box);
        box.appendChild(mk('div', '', '当前生效大脑：' + br.effective_mode + '（配置模式：' + br.configured_mode + '）'));
        box.appendChild(mk('small', '', '自有 LLM 就绪：' + (br.llm_ready ? '是' : '否（请设置 ' + br.llm_api_key_env + '）') +
          ' · 模型：' + br.llm_model + ' · 日预算上限：$' + br.daily_budget_usd));
      }
      if ($('brainMode') && document.activeElement !== $('brainMode')) $('brainMode').value = br.configured_mode || 'auto';
      if ($('brainBaseUrl') && document.activeElement !== $('brainBaseUrl')) $('brainBaseUrl').value = br.llm_base_url || '';
      if ($('brainModel') && document.activeElement !== $('brainModel')) $('brainModel').value = br.llm_model || '';
      if ($('brainInlineImg')) $('brainInlineImg').checked = !!br.mcp_inline_image;
    } catch {}

    try {
      const inp = await api('GET', '/api/input/status');
      const ibox = $('inputStatusBox');
      if (ibox) {
        clearNode(ibox);
        const active = (inp.active_backend && inp.active_backend.name) || 'unknown';
        ibox.appendChild(mk('div', '', '当前激活后端：' + active + ' · 拟人档位：' + inp.profile));
        ibox.appendChild(mk('small', '', 'OU 节律因子：' + Number(inp.current_pace || 0).toFixed(2) +
          ' · Human-Lock：' + (inp.human_lock_active ? '已锁定' : '未锁定')));
      }
      if ($('inputProfile') && document.activeElement !== $('inputProfile')) $('inputProfile').value = inp.profile || 'natural_default';
      if ($('inputBackendPref') && document.activeElement !== $('inputBackendPref')) $('inputBackendPref').value = inp.configured_backend || 'auto';
    } catch {}
  }

  return { bindActions, render };
})();
