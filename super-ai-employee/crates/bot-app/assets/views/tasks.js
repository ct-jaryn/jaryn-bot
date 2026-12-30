window.BzTasksView = (() => {
  const { $, toast, api, clearNode, mk } = window.BzApi;
  let currentCategory = 'general';

  function bindPresets() {
    $('presetInstall').onclick = () => {
      currentCategory = 'software_install';
      $('tName').value = '安装并校验 Visual Studio Code';
      $('tGoal').value = '检查本机是否已安装 Microsoft.VisualStudioCode；未安装则通过 winget 静默安装（需人工批准 Tier 2 审批），安装后验证版本与桌面窗口可正常启动。';
    };
    $('presetBrowser').onclick = () => {
      currentCategory = 'browser_research';
      $('tName').value = '真实浏览器竞品与行业周报收集';
      $('tGoal').value = '启动正式桌面 Chrome/Edge (CDP)，按清单采集目标站点公开更新日志并分阶段落盘检查点，整理输出中文周报；如遇登录或人机验证立刻转人工接管。';
    };
    $('presetOps').onclick = () => {
      currentCategory = 'account_ops';
      $('tName').value = '自有授权账号图文草稿与复核发布';
      $('tGoal').value = '使用保留登录态的员工浏览器打开本人授权账号创作后台，填入本期图文草稿并截图留存；正式发布前提交 Tier 2 审批卡，遇扫码/人机验证自动冻结等待真人完成。';
    };
  }

  function bindActions(onRefresh) {
    bindPresets();
    $('btnCreateTask').onclick = async () => {
      try {
        const mode = $('tSchedule').value;
        const schedule = mode === 'manual' ? { mode: 'manual', enabled: false }
          : mode === 'daily' ? { mode: 'daily', time: '09:00', enabled: true }
          : mode === 'interval' ? { mode: 'interval', interval_minutes: 60, enabled: true }
          : { mode: 'continuous', cooldown_secs: 60, enabled: true };
        await api('POST', '/api/tasks', {
          name: $('tName').value,
          category: currentCategory,
          goal: $('tGoal').value,
          baizhi_project_id: $('tProject').value,
          schedule
        });
        toast('长任务已创建');
        $('tName').value = '';
        $('tGoal').value = '';
        currentCategory = 'general';
        onRefresh();
      } catch (err) { toast(err.message, true); }
    };
    $('btnRefreshTasks').onclick = onRefresh;
  }

  async function render(onRefresh) {
    const tasks = await api('GET', '/api/tasks');
    const tl = $('taskList');
    clearNode(tl);
    if (!tasks.items.length) {
      tl.appendChild(mk('small', '', '暂无任务，请在左侧创建或套用预设。'));
      return;
    }
    tasks.items.forEach(t => {
      const box = mk('div', 'list-item');
      const top = mk('div', 'row');
      top.appendChild(mk('strong', '', t.name + ' (' + t.id + ')'));
      const cls = (t.status === 'waiting_human' || t.status === 'failed') ? 'err'
        : (t.status === 'waiting_approval' ? 'warn' : 'blue');
      top.appendChild(mk('span', 'badge ' + cls, t.status));
      box.appendChild(top);
      box.appendChild(mk('div', '', t.goal));
      box.appendChild(mk('small', '', '步数 ' + t.steps_used + ' · 更新 ' + t.updated_text + (t.note ? ' · ' + t.note : '')));
      const acts = mk('div', 'row gap-top');
      const runBtn = mk('button', '', '启动自主执行');
      runBtn.onclick = async () => {
        try {
          toast('正在按双脑路由启动任务 ' + t.id + ' …');
          await api('POST', '/api/tasks/dispatch', { task_id: t.id, async: true });
          toast('任务 ' + t.id + ' 已提交后台执行，页面将自动同步进度');
          onRefresh();
        } catch (err) { toast(err.message, true); onRefresh(); }
      };
      const pauseBtn = mk('button', 'sec', '暂停');
      pauseBtn.onclick = async () => {
        await api('POST', '/api/tasks/pause', { task_id: t.id });
        toast('已暂停 ' + t.id);
        onRefresh();
      };
      const cpBox = mk('div', 'cp-box hidden');
      const detailBtn = mk('button', 'sec', '检查点');
      detailBtn.onclick = async () => {
        if (!cpBox.classList.contains('hidden')) { cpBox.classList.add('hidden'); return; }
        const detail = await api('GET', '/api/tasks/detail?id=' + encodeURIComponent(t.id));
        clearNode(cpBox);
        const cps = detail.checkpoints || [];
        if (!cps.length) cpBox.appendChild(mk('small', '', '暂无检查点记录。'));
        cps.forEach(c => cpBox.appendChild(mk('div', '', '阶段 #' + c.stage_no + '：' + c.summary + (c.url ? ' [' + c.url + ']' : ''))));
        cpBox.classList.remove('hidden');
      };
      const goalBtn = mk('button', 'sec', '目标树');
      goalBtn.onclick = async () => {
        const g = await api('GET', '/api/tasks/goals?id=' + encodeURIComponent(t.id));
        clearNode(cpBox);
        (g.nodes || []).forEach((n, idx) => cpBox.appendChild(mk('div', '', (idx + 1) + '. [' + n.status + '|' + n.phase_kind + '] ' + n.objective)));
        if ((g.reflections || []).length) cpBox.appendChild(mk('small', '', '最近反思：' + g.reflections[0].next_adjustment));
        cpBox.classList.remove('hidden');
      };
      acts.appendChild(runBtn);
      if (t.status === 'paused' || t.status === 'failed') {
        const resBtn = mk('button', 'warn', '恢复续跑');
        resBtn.onclick = async () => {
          await api('POST', '/api/tasks/resume', { task_id: t.id });
          toast('已恢复 ' + t.id);
          onRefresh();
        };
        acts.appendChild(resBtn);
      } else {
        acts.appendChild(pauseBtn);
      }
      acts.appendChild(detailBtn);
      acts.appendChild(goalBtn);
      box.appendChild(acts);
      box.appendChild(cpBox);
      tl.appendChild(box);
    });
  }

  return { bindActions, render };
})();
