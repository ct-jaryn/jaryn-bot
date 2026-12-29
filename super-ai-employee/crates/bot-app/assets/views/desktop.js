window.BzDesktopView = (() => {
  const { $, toast, api, loadAuthImage, clearNode, mk } = window.BzApi;

  async function refreshWindows() {
    try {
      const res = await api('GET', '/api/desktop/windows');
      const box = $('windowList');
      clearNode(box);
      if (!res.items.length) box.appendChild(mk('small', '', '当前未发现可见窗口。'));
      res.items.forEach(w => {
        const item = mk('div', 'list-item');
        const label = w.title + ' (' + w.process_name + ' · ' + w.rect.width + 'x' + w.rect.height + ')';
        const btn = mk('button', 'sec', '仅抓此窗口');
        btn.onclick = () => {
          $('captureWinQuery').value = w.title;
          doCapture(true);
        };
        const row = mk('div', 'row');
        row.appendChild(mk('span', '', (w.active ? '● ' : '') + label));
        row.appendChild(btn);
        item.appendChild(row);
        box.appendChild(item);
      });
    } catch {}
  }

  async function doCapture(annotate) {
    try {
      const wq = $('captureWinQuery').value.trim();
      const res = await api('POST', '/api/desktop/capture', {
        annotate_som: annotate,
        window_query: wq || undefined
      });
      await loadAuthImage($('screenImg'), '/api/desktop/screenshot?file=latest.png&t=' + Date.now());
      $('somSummary').textContent = '驱动：' + res.backend +
        (res.captured_window ? ' · 窗口：' + res.captured_window : ' · 全桌面') +
        ' · 分辨率 ' + res.width + 'x' + res.height +
        ' · 标注元素数 ' + (res.elements ? res.elements.length : 0);
      toast('桌面抓屏完成');
      refreshWindows();
    } catch (err) { toast(err.message, true); }
  }

  function bindActions() {
    $('btnCaptureSom').onclick = () => doCapture(true);
    $('btnCaptureRaw').onclick = () => doCapture(false);
    $('btnRefreshWindows').onclick = refreshWindows;
  }

  return { bindActions, refreshWindows };
})();
