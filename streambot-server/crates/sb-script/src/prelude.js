// CPH-Objekt für Skripte – dieselben Namen wie in Streamer.bot (C#), soweit sinnvoll.
(function () {
  const call = (op, params) => {
    const r = JSON.parse(__sb_call(op, JSON.stringify(params === undefined ? null : params)));
    if (r && r.__error) throw new Error(r.__error);
    return r ? r.value : null;
  };
  const text = v => (typeof v === 'string' ? v : JSON.stringify(v));
  const log = level => msg => call('core.log', { message: '[' + __sb_name + '] ' + text(msg), level });

  globalThis.console = { log: log('info'), info: log('info'), warn: log('warn'), error: log('error'), debug: log('debug') };

  globalThis.CPH = {
    // Allgemein
    Call: (op, params) => call(op, params || {}),
    LogInfo: log('info'), LogWarn: log('warn'), LogError: log('error'), LogDebug: log('debug'), LogVerbose: log('debug'),
    Wait: ms => call('core.wait', { ms }),
    Between: (min, max) => Math.floor(Math.random() * (max - min + 1)) + min,
    SetArgument: (name, value) => { args[name] = value; },
    TryGetArg: name => (name in args ? args[name] : undefined),
    RunAction: (action, runImmediately = true) => { call('core.runAction', { action, args: args, wait: !!runImmediately }); return true; },
    RunActionById: (action, runImmediately = true) => CPH.RunAction(action, runImmediately),
    TriggerCodeEvent: (triggerName, extra) => call('core.emit', { source: 'Custom', type: 'CodeTrigger', args: Object.assign({ triggerName }, extra || {}) }),
    FetchUrl: url => call('core.fetchUrl', { url }).body,

    // Globale Variablen
    GetGlobalVar: (name, persisted = true) => call('core.getGlobal', { name, persisted }),
    SetGlobalVar: (name, value, persisted = true) => call('core.setGlobal', { name, value, persisted }),
    UnsetGlobalVar: (name, persisted = true) => call('core.unsetGlobal', { name, persisted }),

    // WebSocket-Server
    WebsocketBroadcastJson: json => call('core.broadcastJson', { json: text(json) }),
    WebsocketBroadcastString: s => call('core.broadcastJson', { json: String(s) }),

    // Twitch
    SendMessage: (message, bot = true) => call('twitch.sendMessage', { message: String(message), bot: !!bot }),
    TwitchSendShoutoutByLogin: login => call('twitch.shoutout', { login }),
    TwitchGetExtendedUserInfoByLogin: login => call('twitch.getUserInfoByLogin', { login }),
    TwitchGetUserInfoByLogin: login => call('twitch.getUserInfoByLogin', { login }),
    TwitchAnnounce: (message, color) => call('twitch.announce', { message, color }),

    // OBS
    ObsSetScene: scene => call('obs.setScene', { scene }),
    ObsGetCurrentScene: () => call('obs.getCurrentScene', {}),
    ObsSetSourceVisibility: (scene, source, visible) => call('obs.setSourceVisibility', { scene, source, visible: !!visible }),
    ObsShowSource: (scene, source) => call('obs.setSourceVisibility', { scene, source, visible: true }),
    ObsHideSource: (scene, source) => call('obs.setSourceVisibility', { scene, source, visible: false }),
    ObsSetFilterState: (source, filter, enabled) => call('obs.setFilterState', { source, filter, enabled: !!enabled }),
    ObsSendRaw: (requestType, requestData) => call('obs.request', { requestType, requestData: typeof requestData === 'string' ? JSON.parse(requestData || '{}') : (requestData || {}) }),

    // Dateien (nur im Dateiordner des Servers)
    ReadFile: path => call('files.readText', { path }),
    WriteFile: (path, content, append = false) => call('files.writeText', { path, text: String(content), append }),
    WriteFileBase64: (path, data, maxBytes) => call('files.writeBase64', { path, data, maxBytes }),
    ListFiles: (path, extensions) => call('files.list', { path: path || '', extensions: extensions || [] }),
    ListDirectories: path => call('files.listDirs', { path: path || '' }),
    DeleteFile: path => call('files.delete', { path }),
    MoveFile: (from, to) => call('files.move', { from, to }),
    FileExists: path => call('files.exists', { path }).file,
    DirectoryExists: path => call('files.exists', { path }).dir,
  };
})();
