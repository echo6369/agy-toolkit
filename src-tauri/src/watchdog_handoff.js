// Included inside the watchdog closure so cancellation and pause share its recovery token.
function watchdogEditor() {
  const editors = [...document.querySelectorAll('[contenteditable="true"][aria-label="Message input"]')]
    .filter(ed => ed.getClientRects().length);
  return editors.length === 1 ? editors[0] : null;
}

function clearComposerDraft(ed, text) {
  try {
    if (ed !== watchdogEditor() || ed.innerText !== text) return;
    ed.focus();
    if (document.activeElement !== ed || ed !== watchdogEditor() || ed.innerText !== text) return;
    const range = document.createRange();
    range.selectNodeContents(ed);
    const selection = document.getSelection();
    selection.removeAllRanges();
    selection.addRange(range);
    document.execCommand('delete', false);
  } catch {}
}

async function sendWatchdogText(text, maySend, beforeClick) {
  const ed = watchdogEditor();
  if (!maySend() || !ed || getCancelBtn()) throw Error('发送目标已变化');
  if (ed.innerText !== '' && ed.innerText !== '\n') throw Error('输入框有草稿');
  try {
    if (!insertComposerText(ed, text)) throw Error('写入消息失败');
    const end = Date.now() + 3000;
    do {
      await new Promise(resolve => setTimeout(resolve, 100));
      if (!maySend() || ed !== watchdogEditor() || getCancelBtn()) throw Error('发送前会话已变化');
      if (ed.innerText !== text) throw Error('输入框内容已变化');
      const button = ed.closest('[data-testid="agent-input-box"]')?.querySelector('button[data-testid="send-button"], button[data-testid="input-send-button"]');
      if (button && !button.disabled && button.offsetParent !== null) {
        beforeClick?.();
        button.click();
        return;
      }
    } while (Date.now() < end);
    throw Error('发送按钮未就绪');
  } catch (err) {
    // 只回滚原编辑器中仍由本次自动发送写入的草稿。
    clearComposerDraft(ed, text);
    throw err;
  }
}

async function handoffToNewChat(target, token) {
  const source = state.workspace;
  if (source?.id !== target.convId || !source.transcript || !source.folders.length || !source.project) {
    throw Error('原会话缺少项目、工作目录或任务记录');
  }

  const recordKey = 'agy-toolkit-handoff:' + source.id;
  const attempt = 'turn:' + source.turn;
  const lock = 'agy-toolkit-handoff-' + source.id;
  await navigator.locks.request(lock, { ifAvailable: true }, async acquired => {
    const previous = localStorage.getItem(recordKey);
    if (!acquired || previous === attempt || previous === attempt + ':submitted' || previous === 'child') throw Error('此任务已尝试过新对话');
    const userMessages = () => [...document.querySelectorAll('[data-testid="user-message"]')];
    const project = () => new URLSearchParams(location.search).get('project');
    const projectLink = [...document.querySelectorAll('[data-testid="project-header-actions"] a[href]')]
      .find(a => a.origin === location.origin && a.pathname === '/' &&
        new URLSearchParams(a.search).get('project') === source.project);
    if (!projectLink) throw Error('找不到原项目的新建对话入口');
    let interrupted = false;
    const interrupt = event => { if (event.isTrusted) interrupted = true; };
    function check() {
      if (interrupted || !state.cfg.watchdogNewChat || !canExecuteRecovery(token)) throw Error('操作已取消');
    }
    async function waitFor(read, failure, timeout = 15000) {
      const end = Date.now() + timeout;
      do {
        check();
        const result = read();
        if (result) return result;
        await new Promise(resolve => setTimeout(resolve, 150));
      } while (Date.now() < end);
      throw Error(failure);
    }
    let stopped = false;
    let submitted = false;
    window.addEventListener('pointerdown', interrupt, true);
    window.addEventListener('keydown', interrupt, true);
    try {
      check();
      if (!verifyRecoveryTarget(target, token) || !watchdogEditor() || watchdogEditor().innerText.trim() || isToolRunning()) {
        throw Error('原会话已变化、有草稿或工具仍在执行');
      }
      if (target.mode === 'retry-btn' && (!findRetryBtn() || getCancelBtn())) throw Error('当前轮次的重试状态已变化');
      if (target.mode === 'handoff-retry' && (!source.idle || getCancelBtn())) throw Error('原任务已重新运行');
      const postStop = { ...target, mode: 'send' };
      getCancelBtn()?.click();
      await waitFor(() => {
        if (!verifyRecoveryTarget(postStop, token) || !projectLink.isConnected) throw Error('原会话已变化');
        return !getCancelBtn() && !isToolRunning() && state.workspace !== source &&
          state.workspace?.id === source.id && state.workspace.turn === source.turn && state.workspace.idle;
      }, '未确认原任务已停止');
      stopped = true;
      if (!watchdogEditor() || watchdogEditor().innerText.trim()) throw Error('原会话有草稿');
      projectLink.click();
      const blank = () => location.pathname === '/' && project() === source.project && !userMessages().length;
      await waitFor(() => {
        if (getCurrentConvId() && getCurrentConvId() !== source.id) throw Error('已切到其他会话');
        return blank() && watchdogEditor();
      }, '未进入原项目的新对话');
      const probe = '工作目录核对 ' + crypto.randomUUID() + '。请只回复“就绪”，无需执行任务。';
      await sendWatchdogText(probe, () => { check(); return blank(); }, () => {
        localStorage.setItem(recordKey, attempt + ':submitted');
        submitted = true;
      });
      let childId;
      const ownsProbe = () => {
        const messages = userMessages();
        return messages.length === 1 && messages[0].textContent.includes(probe);
      };
      await waitFor(() => {
        const cid = getCurrentConvId();
        if (!cid) return false;
        if (cid === source.id || (childId && cid !== childId)) throw Error('已切换会话');
        childId = cid;
        if (!ownsProbe()) return false;
        localStorage.setItem(recordKey, attempt);
        localStorage.setItem('agy-toolkit-handoff:' + childId, 'child');
        const child = state.workspace;
        if (child?.id !== childId || !child.idle || getCancelBtn()) return false;
        if (findRetryBtn()) throw Error('新会话的探测消息失败');
        if (![...document.querySelectorAll('[data-testid="agent-response"]')].some(el => el.innerText.trim())) return false;
        if (child.project !== source.project || JSON.stringify(child.folders) !== JSON.stringify(source.folders)) {
          throw Error('新旧会话工作目录不同，未交付任务');
        }
        return watchdogEditor();
      }, '未确认新会话已就绪', 90000);
      const prompt = '请接手原会话尚未完成的任务。原会话 ID 为 ' + source.id +
        '。请先读取本机原始会话记录 ' + source.transcript +
        '，按时间核对用户的任务、后续修正和最近的执行结果。检查当前工作目录和已有改动，从未完成的步骤继续，直到满足用户要求。';
      await sendWatchdogText(prompt, () => {
        check();
        const current = state.workspace;
        return getCurrentConvId() === childId && ownsProbe() && current?.id === childId && current.idle &&
          current.project === source.project && JSON.stringify(current.folders) === JSON.stringify(source.folders);
      });
      await waitFor(() => {
        if (getCurrentConvId() !== childId) throw Error('已离开新会话');
        return userMessages().some(el => el.textContent.includes(prompt));
      }, '任务消息已点击发送，未确认送达');
      state.lastEvent = '新对话已收到原任务：' + source.id.slice(0, 8) + ' → ' + childId.slice(0, 8);
    } catch (err) {
      if (stopped && !submitted) err.handoffRetryTurn = source.turn;
      throw err;
    } finally {
      window.removeEventListener('pointerdown', interrupt, true);
      window.removeEventListener('keydown', interrupt, true);
    }
  });
}
