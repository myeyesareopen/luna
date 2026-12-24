<script lang="ts">
  import { applyLanguage, approvalText, languages, localNotice, ui, tr } from './i18n.svelte';
  import { onMount, tick } from 'svelte';
  import { listen } from '@tauri-apps/api/event';
  import { invoke } from '@tauri-apps/api/core';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import {
    ArrowUp,
    ArrowUpRight,
    ChevronDown,
    ChevronLeft,
    ChevronRight,
    Copy,
    FolderClosed,
    FolderOpen,
    History,
    ListChecks,
    LockKeyhole,
    MessageSquare,
    Minus,
    Mic,
    AudioLines,
    Orbit,
    Plus,
    Power,
    RefreshCw,
    Search,
    Settings2,
    Square,
    Trash2,
    Brain,
    CircleDashed,
    AppWindow,
    X,
  } from 'lucide-svelte';
  import SpeechStage from './SpeechStage.svelte';
  import { controlSpeech, watchSpeech, type Speech } from './speech';
  import Rich from './Rich.svelte';
  import {
    api,
    win,
    date,
    labels,
    busy,
    type Snapshot,
    type Task,
    type Chat,
    type Project,
  } from './api';
  import logo from './luna.svg';
  const orb = getCurrentWindow().label === 'main';
  let speech = $state<Speech>();
  const voice = (action: string) => controlSpeech(action).catch(toast);
  let jobID = $state(''),
    job = $derived(!!jobID),
    chatDraft = '',
    origin = 'chat';
  const drafts: Record<string, string> = {};
  let snap: Snapshot = $state({
    ready: false,
    phase: '',
    preview: '',
    connecting: true,
    error: '',
    models: [],
    cliVersion: '',
    profiles: [],
    profile: null,
    projects: [],
    data: { active: '', chats: [], tasks: [], aliases: {}, memories: [] },
  });
  let chat: Chat | undefined = $derived(snap.data.chats.find((c) => c.id === snap.data.active)),
    tasks: Task[] = $derived(snap.data.tasks),
    currentTask = $derived(tasks.find((t) => t.id === chat?.current_task && t.chat === chat?.id)),
    task: Task | undefined = $derived(tasks.find((t) => t.id === jobID)),
    selected: Project | undefined = $derived(snap.projects.find((p) => p.id === project));
  let screen = $state('chat'),
    project = $state(''),
    root = $state(''),
    text = $state(''),
    filter = $state(''),
    name = $state(''),
    folderPath = $state(''),
    workspace = $state(''),
    alert = $state(''),
    confirm = $state(''),
    copyID = $state(''),
    alias = $state('');
  let visible = $state(true),
    hover = $state(false),
    moving = false,
    sending = $state(false),
    signingIn = $state(false),
    allowWrite = $state(false),
    animating = $state(false);
  let input: HTMLTextAreaElement = $state()!,
    feed: HTMLElement = $state()!,
    previous = $state(''),
    progress = $state(false);
  let alpha = $state(Number(localStorage.getItem('glass') || 95)),
    still = $state(localStorage.getItem('still') === 'true');
  let previousCount = -1,
    taskOnHide = '',
    lastSignal = $state(''),
    signalTimer: number,
    toastTimer: number;
  let recent: { id: string; title: string; ts: number; model: string }[] = $state([]);
  let pos: { x: number; y: number } | undefined = $state(),
    fetching = false,
    pending = false;
  const screens: Record<string, string> = {
    history: '对话记录',
    cleanup: '清理历史对话',
    tasks: '任务列表',
    memory: '记忆',
    settings: '偏好设置',
    projects: '选择项目',
    create: '新建项目',
    sessions: 'Codex 会话',
    overview: '更多',
  };

  let currentJobs = $derived(tasks.filter(busy));
  let includeCurrent = $state(false);
  let clearing = $state(false);
  const protectedChats = $derived(new Set(tasks.filter((t) => busy(t) || t.approval).map((t) => t.chat)));
  const cleanupChats = $derived(snap.data.chats.filter((c) =>
    !c.private && !protectedChats.has(c.id) && (includeCurrent || c.id !== snap.data.active)
  ));
  async function clearHistory() {
    if (clearing || !cleanupChats.length || snap.phase || !snap.ready) return;
    const ids = cleanupChats.map((c) => c.id);
    clearing = true;
    try {
      if (await run('clear_history', {
        profile: snap.profile, active: snap.data.active, ids, includeCurrent, confirmed: true,
      })) {
        await page('chat');
        toast(tr('已清理 {0} 条对话', String(ids.length)));
      }
    } finally {
      clearing = false;
    }
  }
  $effect(() => {
    if (!orb) void invoke('speech_project', { project, root }).catch(toast);
  });
  let approval = $derived(currentJobs.find((t) => t.approval));

  let mood = $derived(
    currentJobs.some((t) => t.approval)
      ? 'wait'
      : snap.phase || currentJobs.length
        ? 'busy'
        : snap.error
          ? 'error'
          : lastSignal || (hover ? 'hover' : 'idle'),
  );
  $effect(() => {
    const key = task && `${task.id}-${task.ts}-${task.read_only}`;
    if (task && key && previous !== key) {
      previous = key;
      allowWrite = !task.read_only && !task.lookup;
    }
  });
  function toast(message: unknown) {
    alert = localNotice(String(message));
    clearTimeout(toastTimer);
    toastTimer = window.setTimeout(() => (alert = ''), 5500);
  }
  async function refresh() {
    if (fetching) {
      pending = true;
      return;
    }
    fetching = true;
    try {
      const next = await api<Snapshot>('state');
      const n = next.data.tasks.filter(busy).length;
      if (n < previousCount) {
        lastSignal = next.data.tasks.some((t) => t.status === 'failed') ? 'error' : 'done';
        clearTimeout(signalTimer);
        signalTimer = window.setTimeout(() => (lastSignal = ''), 4500);
      }
      previousCount = n;
      const ch = next.data.chats.find((c) => c.id === next.data.active);
      if (next.data.active !== snap.data.active || next.profile !== snap.profile) includeCurrent = false;
      const scroll =
        ch?.id !== chat?.id ||
        ((ch?.messages.length !== chat?.messages.length ||
          ch?.messages.at(-1)?.text !== chat?.messages.at(-1)?.text ||
          !!next.preview) &&
          (!feed ||
            feed.scrollHeight - feed.scrollTop - feed.clientHeight < 90 ||
            ch?.messages.at(-1)?.role === 'user'));
      if (snap.profile && next.profile !== snap.profile) {
        text = chatDraft = project = root = jobID = confirm = '';
        for (const id of Object.keys(drafts)) delete drafts[id];
        recent = [];
      }
      if (next.preferences && next.preferences.workspace !== ui.workspace)
        workspace = next.preferences.workspace;
      applyLanguage(next.preferences);
      snap = next;
      if (project && !snap.projects.some((p) => p.id === project)) {
        project = '';
        root = '';
      }
      if (scroll) {
        await tick();
        bottom();
      }
    } catch (e) {
      toast(e);
    } finally {
      fetching = false;
      if (pending) {
        pending = false;
        void refresh();
      }
    }
  }
  function bottom() {
    if (feed) feed.scrollTop = feed.scrollHeight;
  }
  async function run(op: string, args: Record<string, unknown> = {}) {
    try {
      await api(op, args);
      await refresh();
      return true;
    } catch (e) {
      toast(e);
      return false;
    }
  }
  async function page(to: string) {
    screen = to;
    if (to === 'cleanup') includeCurrent = false;
    if (to === 'settings') workspace = ui.workspace;
    filter = '';
    confirm = '';
    alias = snap.data.aliases[project] || '';
    await tick();
    if (screen === 'chat') {
      bottom();
      input?.focus();
      if (input) resize();
    }
  }
  async function viewTask(id: string) {
    if (!job) {
      origin = screen;
      chatDraft = text;
    } else {
      drafts[jobID] = text;
    }
    confirm = '';
    jobID = id;
    text = drafts[id] || '';
    previous = '';
    await tick();
    if (input) resize();
  }
  async function exitTask() {
    drafts[jobID] = text;
    jobID = '';
    text = chatDraft;
    previous = '';
    await page(origin);
    if (input) resize();
  }
  async function send() {
    if (sending || !text.trim() || (!job && snap.phase) || !snap.ready) return;
    if (job && task?.legacy && confirm !== task.id) {
      confirm = task.id;
      toast(tr('将把上次摘要和补充要求交给新的 Codex 会话。再次发送以确认。'));
      return;
    }
    sending = true;
    const content = text;
    if (
      await run(job ? 'continue' : 'send', {
        id: jobID,
        text: content,
        project,
        root,
        write: allowWrite,
        confirmed: !!task?.legacy && confirm === jobID,
      })
    ) {
      if (text === content) text = '';
      if (input) input.style.height = '';
    }
    sending = false;
    input?.focus();
  }
  async function create() {
    if (
      name.trim() &&
      (await run('send', {
        text: tr('新建项目「{0}」', name.trim()),
        mode: 'new_project',
        createOnly: true,
        name: name.trim(),
      }))
    ) {
      name = '';
      choose();
      await page('chat');
    }
  }
  async function changeChat(id = '', priv = false) {
    if (await run(id ? 'switch' : 'new', { id, private: priv })) {
      text = '';
      choose();
      await page('chat');
    }
  }
  function choose(p?: Project, r = '') {
    project = p?.id || '';
    root = r;
    void page('chat');
  }
  function resize() {
    input.style.height = 'auto';
    input.style.height = Math.min(104, input.scrollHeight) + 'px';
  }
  function key(e: KeyboardEvent) {
    if (e.key === 'Escape' && !e.isComposing) {
      if (job) exitTask();
      else if (screen !== 'chat') page('chat');
      else win('hide');
    }
    if (e.ctrlKey && e.key === ',' && !orb && !job) {
      e.preventDefault();
      page('overview');
    }
    if (e.ctrlKey && e.key === 'h' && !orb && !job) {
      e.preventDefault();
      page('history');
    }
    if (e.ctrlKey && e.key === 'j' && !orb && !job) {
      e.preventDefault();
      page('tasks');
    }
    if (e.ctrlKey && e.key === 'n' && !job && !orb) {
      e.preventDefault();
      changeChat();
    }
  }
  function enter(e: KeyboardEvent) {
    if (e.key === 'Enter' && !e.shiftKey && !e.isComposing && e.keyCode !== 229) {
      e.preventDefault();
      void send();
    }
  }
  async function copy(t: string, k: string) {
    try {
      await navigator.clipboard.writeText(t);
      copyID = k;
      setTimeout(() => (copyID = ''), 1300);
    } catch {
      toast(tr('请选中文字后复制'));
    }
  }
  function down(e: PointerEvent) {
    if (e.button === 0) {
      moving = false;
      pos = { x: e.screenX, y: e.screenY };
    }
  }
  function move(e: PointerEvent) {
    if (!pos || !(e.buttons & 1)) return;
    if (Math.hypot(e.screenX - pos.x, e.screenY - pos.y) > 4) {
      moving = true;
      pos = undefined;
      void win('drag');
    }
  }
  function orbClick(e: MouseEvent) {
    pos = undefined;
    if (moving && e.detail !== 0) {
      moving = false;
      return;
    }
    animating = true;
    setTimeout(
      () => {
        win('toggle');
        animating = false;
      },
      still ? 0 : 145,
    );
  }
  async function sessions(p: Project, r: string) {
    project = p.id;
    root = r;
    recent = [];
    progress = true;
    await page('sessions');
    try {
      recent = await api('sessions', { project, root });
    } catch (e) {
      toast(e);
    } finally {
      progress = false;
    }
  }
  // Keep the entire scrollport interactive, including transparent gaps.
  // Scrolling and streaming new messages never change the native window shape.
  let panelReady = $state(false);
  const conversation = $derived(screen === 'chat' && !job);
  function syncPanelRegion() {
    if (!orb && visible && panelReady) {
      void invoke('chat_region', { conversation }).catch(toast);
    }
  }
  $effect(syncPanelRegion);

  async function panelOpen() {
    const reopening = !visible;
    visible = true;
    if (orb) return;
    panelReady = false;
    await refresh();
    const requested = await invoke<'overview' | 'cleanup' | null>('take_menu');
    if (requested || (job && (!task || taskOnHide !== (chat?.current_task || ''))) || (reopening && !job && screen !== 'chat')) {
      if (job) {
        drafts[jobID] = text;
        jobID = '';
        text = chatDraft;
      }
      await page(requested ?? 'chat');
    }
    if (screen === 'chat' && !job) {
      input?.focus();
      bottom();
    }
    // The opening region is empty. WebView2 can throttle animation frames
    // when occluded, so submit this first layout immediately after DOM flush.
    await tick();
    panelReady = true;
  }
  function prefs() {
    localStorage.setItem('glass', String(alpha));
    localStorage.setItem('still', String(still));
  }
  onMount(() => {
    const stopSpeech = watchSpeech((value) => (speech = value));
    const un = [
      listen('luna-update', refresh),
      listen('panel-open', panelOpen),
      listen('panel-close', () => {
        taskOnHide = chat?.current_task || '';
        visible = false;
        panelReady = false;
      }),
    ];
    const storage = () => {
      still = localStorage.getItem('still') === 'true';
    };
    window.addEventListener('storage', storage);
    if (orb) void refresh();
    else void panelOpen();
    return () => {
      stopSpeech();
      window.removeEventListener('storage', storage);
      un.forEach(async (p) => (await p)());
    };
  });
</script>

<svelte:window onkeydown={key} onresize={syncPanelRegion} />
{#if orb}
  <button
    class={['floating', { animating, voicing: !!speech?.origin }]}
    aria-label={tr('打开 Luna')}
    title={speech?.enabled ? 'Luna · ' + tr(speech.message) : tr('Luna · 点击展开，拖动移动')}
    onclick={orbClick}
    onpointerdown={down}
    onpointermove={move}
    onpointerup={() => (pos = undefined)}
    onmouseenter={() => (hover = true)}
    onmouseleave={() => (hover = false)}
    oncontextmenu={(e) => {
      e.preventDefault();
      win('menu');
    }}
  >
    <SpeechStage {mood} {still} {visible} status={speech} />
    {#if speech?.enabled && !speech.origin}
      <span class={['mic-light', { offline: speech.phase === 'error' }]}></span>
    {/if}
    {#if currentJobs.length && !speech?.origin}<span class={['counter', { waiting: !!approval }]}
        >{approval ? '!' : currentJobs.length}</span
      >{/if}
  </button>
{:else}
  <main class={{ job, still, shown: visible, conversation }} style:--opacity={alpha / 100}>
    {#if job}
      <header>
        <button class="icon" aria-label={tr('返回')} title={tr('返回')} onclick={exitTask}
          ><ChevronLeft /></button
        >
        <div class="brand" data-tauri-drag-region><b>{tr('任务详情')}</b></div>
        <button
          class="icon"
          aria-label={tr('回到对话')}
          title={tr('回到对话')}
          onclick={() => {
            origin = 'chat';
            exitTask();
          }}><MessageSquare /></button
        >
        <button
          class="icon"
          aria-label={tr('收起')}
          title={tr('收起，后台继续运行')}
          onclick={() => win('hide')}><Minus /></button
        >
      </header>
      {#if task}
        <section class="taskBody">
          <div class="row">
            <span class={['pill', { warn: task.status === 'failed' || task.status === 'waiting' }]}
              >{tr(labels[task.status])}</span
            >
            {#if task.id === chat?.current_task}
              <span class="pill">{tr('当前任务')}</span>
            {:else if !task.legacy && !chat?.private}
              <button class="sub" onclick={async () => {
                if (await run('select_task', {id: jobID})) {
                  project = root = '';
                  origin = 'chat';
                  await exitTask();
                }
              }}>{tr('设为当前任务')}</button>
            {/if}
          </div>
          <h2>{task.title}</h2>
          {#if task.bound && task.id === chat?.current_task && snap.wakeLabel && !busy(task)}
            <button class="sub" onclick={() => run('bind_task_window', {id: jobID})}
              >{tr('改用窗口')} · {snap.wakeLabel}</button>
          {/if}
          {#if task.legacy}
            <p class="small">{tr('旧任务仅保留本地记录。继续时会将摘要交给新的 Codex 会话。')}</p>
            {#if task.checkpoint}<details>
                <summary>{tr('查看将发送的摘要')}</summary>
                <p class="small">{task.checkpoint}</p>
              </details>{/if}
          {:else}
            <p class="small">
              {task.model} · {task.effort}{task.computer ? ' · ' + tr('电脑操控') : ''}
            </p>
          {/if}
          {#if task.status === 'unknown'}
            <p class="small">{tr('上次连接意外中断。请先核对产物，确认后可在新会话补充要求。')}</p>
            <button class="sub" onclick={() => run('acknowledge', { id: jobID })}
              >{tr('我已核对，允许后续新开会话')}</button
            >
          {/if}
          <button class="path" title={task.root} onclick={() => run('folder', { id: jobID })}
            ><FolderOpen size={16} /><span>{task.root}</span><ArrowUpRight size={14} /></button
          >
          <details>
            <summary>{tr('任务要求')} · {task.prompts.length}</summary>{#each task.prompts as msg}<p
                class="pre"
              >
                {msg}
              </p>{/each}
          </details>
          <details>
            <summary>{tr('执行记录')} · {task.progress.length}</summary>
            {#each task.progress as msg}<p class="small">{localNotice(msg)}</p>{/each}
            {#if task.window}<p class="small">
                {tr('上下文约')}
                {Math.round((task.usage / task.window) * 100)}% · {task.usage.toLocaleString(
                  ui.locale,
                )}
                /
                {task.window.toLocaleString()}
              </p>{/if}
            <p class="small">{task.session}</p>
          </details>
          {#if task.approval}
            <div class="approval">
              <b>{tr('需要你批准')}</b>
              <pre>{approvalText(task.approval[1])}</pre>
              <div class="row">
                {#each [false, true] as yes}<button
                    class={['chip', { accent: yes }]}
                    onclick={() => run('approve', { id: jobID, key: task?.approval?.[0], yes })}
                    >{yes ? tr('允许这一次') : tr('拒绝')}</button
                  >{/each}
              </div>
            </div>
          {:else if busy(task)}<p class="live">
              <CircleDashed class="spin" size={17} />{localNotice(task.stage)}
            </p>{/if}
          {#if task.result || task.partial}<article class="result">
              <Rich
                onLinkError={toast}
                text={['failed', 'stopped'].includes(task.status)
                  ? localNotice(task.result)
                  : task.result || task.partial}
                streaming={!task.result && busy(task)}
              />
            </article>{/if}
          <div class="row">
            {#if !busy(task) && task.session}<button
                class="sub"
                onclick={async () => {
                  if (await run('verify', { id: jobID }))
                    toast(tr('Codex 会话存在，请根据产物核实执行结果。'));
                }}><RefreshCw size={14} />{tr('核对记录')}</button
              >{/if}
            {#if task.result}<button class="sub" onclick={() => copy(task?.result || '', 'task')}
                ><Copy size={14} />{copyID === 'task' ? tr('已复制') : tr('复制结果')}</button
              >{/if}
            {#if busy(task)}<button class="sub warn" onclick={() => run('stop', { id: jobID })}
                ><Square size={13} />{tr('停止任务')}</button
              >{/if}
          </div>
        </section>
        <footer>
          <div class="compose">
            <textarea
              rows="1"
              bind:this={input}
              bind:value={text}
              oninput={resize}
              onkeydown={enter}
              aria-label={tr('继续任务')}
              placeholder={busy(task) ? tr('补充要求…') : tr('继续这个任务…')}
            ></textarea>
            <div class="row">
              {#if task.lookup || task.computer || busy(task)}<span class="muted"
                  >{task.read_only || task.lookup ? tr('只读') : tr('完全访问')} · {task.name}</span
                >
              {:else}<label class="muted"
                  ><input type="checkbox" bind:checked={allowWrite} /> {tr('允许完全访问')}</label
                >{/if}
              <button
                class="send"
                disabled={sending ||
                  !text.trim() ||
                  task.status === 'waiting' ||
                  task.status === 'unknown' ||
                  task.status === 'stopping'}
                onclick={send}
                aria-label={tr('发送')}><ArrowUp /></button
              >
            </div>
          </div>
        </footer>
      {:else}<div class="empty">{tr('正在读取任务…')}</div>{/if}
    {:else if screen === 'chat'}
      <section class="messages" bind:this={feed} aria-live="polite">
        <div class="stack">
          {#each chat?.messages || [] as m}
            <div class={['message', { user: m.role === 'user' }]}>
              <div class="bubble" aria-label={m.role === 'user' ? tr('我') : 'Luna'} role="group">
                <Rich
                  onLinkError={toast}
                  text={m.role === 'assistant' && m.tag === '提示' ? localNotice(m.text) : m.text}
                />
              </div>
            </div>
          {/each}
          {#if snap.preview}
            <div class="message">
              <div class="bubble"><Rich onLinkError={toast} text={snap.preview} streaming /></div>
            </div>
          {/if}
          {#if approval}
            <div class="message">
              <button class="bubble request" onclick={() => viewTask(approval!.id)}
                >{tr('「{0}」需要你确认，点这里查看。', approval.title)}</button
              >
            </div>
          {/if}
          {#if snap.error}
            <div class="message">
              {#if snap.error.includes('登录 Codex')}
                <button class="bubble request" onclick={() => page('settings')}
                  >{tr('点这里登录 Codex')}</button
                >
              {:else}
                <button class="bubble request" onclick={() => run('init')}
                  >{localNotice(snap.error)} {tr('点这里重试。')}</button
                >
              {/if}
            </div>
          {/if}
        </div>
      </section>
      {#if currentTask && !chat?.private}
        <button class="window-target current-task" title={currentTask.title}
          onclick={() => viewTask(currentTask!.id)}>
          <ListChecks size={15} />{tr('当前任务')}<bdi>{currentTask.title}</bdi><ChevronRight size={14} />
        </button>
      {/if}
      {#if snap.windowLabel && !chat?.private}
        <div class="window-target" title={tr('仅在你要求时读取此窗口') + ' · ' + snap.windowLabel}>
          <AppWindow size={15} />
          <bdi>{snap.windowLabel}</bdi>
          <button
            aria-label={tr('取消关联窗口')}
            title={tr('取消关联窗口')}
            onclick={async () => {
              await run('dismiss_window');
              input?.focus();
            }}><X size={14} /></button
          >
        </div>
      {/if}
      <div class="entrybar">
        <textarea
          rows="1"
          bind:this={input}
          bind:value={text}
          oninput={resize}
          onkeydown={enter}
          aria-label={tr('消息')}
          placeholder={chat?.private
            ? tr('临时聊天') + '…'
            : selected
              ? tr('发给「{0}」…', selected.name)
              : tr('和 Luna 说点什么…')}
        ></textarea>
        {#if snap.phase}
          <button
            class="send busy"
            aria-label={tr('停止')}
            onclick={() => run('stop', { id: 'front' })}
            ><Square size={13} fill="currentColor" /></button
          >
        {:else if text.trim()}
          <button
            class="send"
            disabled={!snap.ready || sending}
            onclick={send}
            aria-label={tr('发送')}><ArrowUp /></button
          >
        {:else}
          <button class="fold" aria-label={tr('收起')} onclick={() => win('hide')}
            ><ChevronDown size={18} /></button
          >
        {/if}
      </div>
    {:else}
      <header>
        <button
          class="icon"
          aria-label={tr('返回')}
          onclick={() =>
            page(
              ['sessions', 'create'].includes(screen)
                ? 'projects'
                : ['settings', 'memory'].includes(screen)
                  ? 'overview'
                  : 'chat',
            )}><ChevronLeft /></button
        >
        <div class="brand" data-tauri-drag-region><b>{tr(screens[screen])}</b></div>
        {#if screen === 'projects'}<button
            class="icon"
            aria-label={tr('刷新项目')}
            onclick={() => run('init')}><RefreshCw /></button
          >{/if}
        <button
          class="icon"
          title={tr('收起') + ' · Esc'}
          aria-label={tr('收起')}
          onclick={() => win('hide')}><Minus /></button
        >
      </header>
      <section class="list">
        {#if screen === 'overview'}
          <div class="identity">
            <img src={logo} alt="" />
            <div><h2>Luna</h2></div>
          </div>
          {#each [{ id: 'tasks', icon: ListChecks }, { id: 'projects', icon: FolderOpen }, { id: 'memory', icon: Brain }, { id: 'settings', icon: Settings2 }] as link}
            <button class="item" onclick={() => page(link.id)}
              ><link.icon size={18} /><span>{tr(screens[link.id])}</span><ChevronRight
                size={16}
              /></button
            >
          {/each}
          <button class="item" onclick={() => changeChat()}
            ><Plus size={17} /><span>{tr('新对话')}</span></button
          >
          <button class="item" onclick={() => page('history')}
            ><History size={17} /><span>{tr('对话记录')}</span></button
          >
          <button class="item" onclick={() => page('cleanup')}
            ><Trash2 size={17} /><span>{tr('清理历史对话')}</span></button
          >
          <button class="item" onclick={() => changeChat('', true)}
            ><LockKeyhole size={17} /><span>{tr('开始临时聊天')}</span></button
          >
          <button class="item" onclick={() => win('quit')}
            ><Power size={17} /><span>{tr('退出 Luna')}</span></button
          >
        {:else if screen === 'cleanup'}
          <div class="cleanup">
            <p>{tr('仅删除当前本地档案的对话，无法撤销。任务记录、项目和记忆会保留。')}</p>
            <p class="small">{tr('跳过临时对话和仍有任务运行的对话。')}</p>
            {#if chat && !chat.private && !protectedChats.has(chat.id)}
              <label class="row"><input type="checkbox" bind:checked={includeCurrent} disabled={clearing} />
                {tr('同时清理当前对话')}</label>
            {/if}
            <div class="row">
              <button class="sub" disabled={clearing} onclick={() => page('chat')}>{tr('取消')}</button>
              <button class="sub warn" disabled={!snap.ready || !!snap.phase || clearing || !cleanupChats.length}
                onclick={clearHistory}><Trash2 size={15} />{tr('清理 {0} 条对话', String(cleanupChats.length))}</button>
            </div>
            {#if !cleanupChats.length}
              <p class="small">{tr('没有可清理的历史对话。')}</p>
            {/if}
          </div>
          {#each cleanupChats as c (c.id)}
            <div class="entry">
              <MessageSquare size={15} /><span>{c.messages.length ? c.title : tr(c.title)}</span>
              <small>{tr('消息数')} · {c.messages.length}</small>
            </div>
          {/each}
        {:else if screen === 'history'}
          <button class="item highlight" onclick={() => changeChat()}
            ><Plus size={16} /> {tr('新对话')}</button
          >
          {#each snap.data.chats.filter((c) => !c.private) as c}
            <div class="entry">
              <button
                class={['item', { active: c.id === chat?.id }]}
                onclick={() => changeChat(c.id)}
                ><MessageSquare size={16} /><span
                  >{c.messages.length ? c.title : tr(c.title)}<small
                    >{tr('消息数')} · {c.messages.length}</small
                  ></span
                ></button
              >
              <button
                class="micro"
                title={tr('删除 Luna 对话，不删除 Codex 任务')}
                aria-label={tr('删除对话')}
                onclick={() => {
                  if (confirm === c.id) {
                    run('removeChat', { id: c.id });
                    confirm = '';
                  } else confirm = c.id;
                }}
                >{#if confirm === c.id}{tr('确认删除')}{:else}<Trash2 size={15} />{/if}</button
              >
            </div>
          {/each}
        {:else if screen === 'tasks'}
          {#each tasks as t}
            <button class="item" onclick={() => viewTask(t.id)}
              ><span><b>{t.title}</b><small>{t.name} · {date(t.ts)}</small></span><i class="pill"
                >{tr(labels[t.status])}</i
              ><ChevronRight size={14} /></button
            >
          {:else}<div class="empty">
              <ListChecks size={30} />{tr('还没有任务')}<button
                class="chip"
                onclick={() => {
                  page('chat');
                }}>{tr('开始一项任务')}</button
              >
            </div>{/each}
        {:else if screen === 'projects'}
          <div class="filter">
            <Search size={16} /><input
              aria-label={tr('搜索项目')}
              bind:value={filter}
              placeholder={tr('项目名称、目录或别名')}
            />
          </div>
          <div class="row">
            <button class={['sub', { active: !project }]} onclick={() => choose()}
              ><Orbit size={16} />{tr('自动选择')}</button
            >
            <button class="sub" onclick={() => page('create')}
              ><Plus size={16} />{tr('新建项目')}</button
            >
          </div>
          <p class="small">
            {tr('未指定项目时，任务在 assistant 目录执行。这里仅列出由 Luna 管理的项目。')}
          </p>
          {#each snap.projects.filter( (p) => (p.name + ' ' + p.roots.join(' ') + ' ' + (snap.data.aliases[p.id] || ''))
                .toLowerCase()
                .includes(filter.toLowerCase()) ) as p}
            {#each p.roots as r}
              <div class="entry">
                <button
                  class={['item', { active: project === p.id && root === r }]}
                  onclick={() => choose(p, r)}
                  title={r + ' · ' + p.id}
                  ><FolderClosed size={17} /><span
                    >{p.name}
                    {snap.data.aliases[p.id] || ''}<small>{p.id.slice(-6)} · {r}</small></span
                  ></button
                >
                <button
                  class="micro"
                  title={tr('查看最近的 Codex 会话')}
                  aria-label={tr('查看历史会话')}
                  onclick={() => sessions(p, r)}><History size={16} /></button
                >
              </div>
            {/each}
          {/each}
        {:else if screen === 'sessions'}
          <h3>{selected?.name}</h3>
          <p class="small">{root}</p>
          {#if progress}<p class="live">{tr('正在加载历史记录…')}</p>
          {:else}{#each recent as session}
              <button class="item" onclick={() => viewTask(session.id)}
                ><span>{session.title || tr('未命名会话')}<small>{date(session.ts)}</small></span
                ><ArrowUpRight size={15} /></button
              >
            {:else}<p class="muted">{tr('没有匹配到近期会话。')}</p>{/each}{/if}
        {:else if screen === 'create'}
          <h3>{tr('项目名称')}</h3>
          <input
            class="field"
            placeholder={tr('例如，周报工具')}
            bind:value={name}
            onkeydown={(e) => {
              if (e.key === 'Enter' && !e.isComposing) create();
            }}
          />
          <p class="small">{tr('工作目录')} · {ui.workspace}</p>
          <button class="chip accent" disabled={!name.trim() || !!snap.phase} onclick={create}
            ><Plus size={15} />{tr('创建项目')}</button
          >
          <h3>{tr('添加已有目录')}</h3>
          <input class="field" placeholder={tr('输入本机项目的绝对路径')} bind:value={folderPath} />
          <button
            class="sub"
            disabled={!folderPath.trim()}
            onclick={async () => {
              if (await run('add_folder', { text: folderPath.trim() })) {
                folderPath = '';
                await page('projects');
              }
            }}><FolderOpen size={15} />{tr('添加到项目列表')}</button
          >
        {:else if screen === 'memory'}
          <p class="small">{tr('说“记住……”即可添加。锁定项目时只在该项目生效。')}</p>
          {#each snap.data.memories as mem}
            <div class="entry">
              <div class="memory">
                {mem.text}<small
                  >{mem.scope
                    ? snap.projects.find((p) => p.id === mem.scope)?.name || tr('项目')
                    : tr('个人')} ·
                  {date(mem.ts)}</small
                >
              </div>
              <button
                class="micro"
                title={tr('忘记')}
                aria-label={tr('忘记')}
                onclick={() => run('forget', { id: mem.id })}><Trash2 size={15} /></button
              >
            </div>
          {:else}<div class="empty"><Brain size={30} />{tr('还没有保存的记忆')}</div>{/each}
        {:else if screen === 'settings'}
          <label class="setting language">
            <span>{tr('界面语言')}</span>
            <select
              class="field"
              value={ui.language}
              onchange={async (e) => {
                const select = e.currentTarget;
                if (!(await run('preference', { id: 'language', text: select.value })))
                  select.value = ui.language;
              }}
            >
              <option value="auto">{tr('跟随系统')}</option>
              {#each Object.entries(languages) as [code, label]}
                <option value={code} lang={code}>{label}</option>
              {/each}
            </select>
          </label>
          <p class="small">{tr('回复跟随你使用的语言。')}</p>
          <h3>{tr('工作目录')}</h3>
          <div class="row workspace">
            <input
              class="field"
              aria-label={tr('工作目录')}
              title={workspace}
              bind:value={workspace}
            />
            <button
              class="chip"
              disabled={!workspace.trim() || workspace.trim() === ui.workspace}
              onclick={async () => {
                if (await run('preference', { id: 'workspace', text: workspace.trim() })) {
                  workspace = ui.workspace;
                  toast(tr('工作目录已更新'));
                }
              }}>{tr('保存')}</button
            >
          </div>
          <p class="small">{tr('新项目和 assistant 目录将使用此位置。已有文件不会移动。')}</p>
          <h3>{tr('内置 Codex CLI')} {snap.cliVersion}</h3>
          <p class="small">
            {snap.connecting
              ? tr('正在连接…')
              : snap.models.length
                ? tr('已连接本机 Codex 账号')
                : tr('未连接')}
          </p>
          {#if snap.models.length}
            <div class="small">
              {#each snap.models as profile}
                <div>{tr(profile.label)} · {profile.model} · {profile.effort}</div>
              {/each}
            </div>
          {/if}
          <p class="small">{tr('使用内置 CLI 和本机 Codex 登录状态，无需单独安装或填写密钥。')}</p>
          {#if !snap.models.length && snap.ready}
            <button
              class="sub"
              disabled={signingIn || snap.connecting}
              onclick={async () => {
                signingIn = true;
                try {
                  await run('login');
                } finally {
                  signingIn = false;
                }
              }}>{signingIn ? tr('请在浏览器完成登录…') : tr('登录 Codex')}</button
            >
          {/if}
          <p class="small">
            {tr('联网查询使用 Codex 搜索。电脑操作需要本机启用 Computer Use 插件。')}
          </p>
          {#if snap.error}<p class="small">{localNotice(snap.error)}</p>{/if}
          {#if snap.profiles.length > 1}
            <h3>{tr('本地档案')}</h3>
            {#each snap.profiles as id, i}
              <button
                class={['sub', { active: id === snap.profile }]}
                disabled={id === snap.profile ||
                  snap.connecting ||
                  !!snap.phase ||
                  currentJobs.length > 0}
                onclick={() => run('profile', { id })}>{tr('档案')} {i + 1} · {id.slice(-6)}</button
              >
            {/each}
          {/if}
          <h3>{tr('语音对话')}</h3>
          <label class="setting">
            <span class="row"><Mic size={16} />{tr('本地唤醒「露娜」')}</span>
            <input
              type="checkbox"
              checked={speech?.enabled ?? false}
              onchange={(e) => voice(e.currentTarget.checked ? 'enable' : 'disable')}
            />
          </label>
          <div class="speech-settings">
            <div class="row">
              <span role="status" class={{ offline: speech?.phase === 'error' }}
                >{speech?.phase === 'speaking' ? speech.message : tr(speech?.message || '')}</span
              >
              {#if speech?.origin || speech?.phase === 'loading'}
                <button class="sub" onclick={() => voice('stop')}
                  ><Square size={13} />{tr('结束语音')}</button
                >
              {:else}
                <button
                  class="sub"
                  title={tr('使用本地合成语音自检，不开麦、不发送消息')}
                  onclick={() => voice('preview')}
                  ><AudioLines size={16} />{tr('预览并自检')}</button
                >
              {/if}
            </div>
            {#if speech?.phase === 'error' && speech.enabled}
              <button class="sub" onclick={() => voice('retry')}
                ><RefreshCw size={14} />{tr('重新连接麦克风')}</button
              >
            {/if}
          </div>
          <p class="small">
            {tr(
              '可直接说“露娜，今天几号”。播完后 10 秒内可继续问，说“结束对话”或按 Ctrl + Shift + M 收起。音频只在本机处理，识别出的指令会发送到 Codex。预览使用本地示例，不发送消息。',
            )}
          </p>
          <h3>{tr('外观')}</h3>
          <label class="setting"
            >{tr('卡片不透明度')}
            <input
              aria-label={tr('卡片不透明度')}
              type="range"
              min="72"
              max="99"
              bind:value={alpha}
              oninput={() => tick().then(prefs)}
            />
            {alpha}%</label
          >
          <label class="setting"
            >{tr('减少动态效果')}
            <input
              type="checkbox"
              bind:checked={still}
              onchange={() => tick().then(prefs)}
            /></label
          >
          <button class="sub" onclick={() => win('dock')}>{tr('小球回到右下角')}</button>
          {#if selected}
            <h3>{tr('{0} 的别名', selected.name)}</h3>
            <div class="row">
              <input class="field" placeholder={tr('例如，后台')} bind:value={alias} /><button
                class="chip"
                onclick={async () => {
                  if (await run('alias', { id: project, text: alias })) toast(tr('别名已更新'));
                }}>{tr('保存')}</button
              >
            </div>
          {/if}
          <button class="sub" disabled={snap.connecting} onclick={() => run('init')}
            ><RefreshCw size={14} />{tr('重新连接')}</button
          >
          <p class="small">
            {tr(
              'Ctrl + Shift + Space 展开或收起。Esc 收起。Shift + Enter 换行。退出会中断正在执行的任务。',
            )}
          </p>
        {/if}
      </section>
    {/if}
    {#if alert}<button class="toast" onclick={() => (alert = '')}>{alert}</button>{/if}
  </main>
{/if}
