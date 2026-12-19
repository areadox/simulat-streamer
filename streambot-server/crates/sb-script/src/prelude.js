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

    // Warteschlangen, Actions/Befehle/Timer an- und ausschalten
    PauseActionQueue: queue => { call('core.queuePause', { queue }); return true; },
    ResumeActionQueue: (queue, clear = false) => { call('core.queueResume', { queue, clear: !!clear }); return true; },
    ClearActionQueue: queue => call('core.queueClear', { queue }),
    PauseAllActionQueues: () => { call('core.queuePause', {}); return true; },
    ResumeAllActionQueues: () => { call('core.queueResume', {}); return true; },
    EnableAction: action => { call('core.setActionEnabled', { action, enabled: true }); return true; },
    DisableAction: action => { call('core.setActionEnabled', { action, enabled: false }); return true; },
    EnableActionById: action => CPH.EnableAction(action),
    DisableActionById: action => CPH.DisableAction(action),
    ActionExists: action => call('core.actionExists', { action }),
    EnableCommand: command => { call('core.setCommandEnabled', { command, enabled: true }); return true; },
    DisableCommand: command => { call('core.setCommandEnabled', { command, enabled: false }); return true; },
    EnableTimer: timer => { call('core.setTimerEnabled', { timer, enabled: true }); return true; },
    DisableTimer: timer => { call('core.setTimerEnabled', { timer, enabled: false }); return true; },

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
    SetChannelTitle: title => call('twitch.updateChannel', { title }),
    SetChannelGame: game => call('twitch.updateChannel', { game }),
    TwitchPollCreate: (title, choices, duration = 60, pointsPerVote = 0) => call('twitch.createPoll', { title, choices, duration, pointsPerVote }),
    TwitchPollTerminate: id => call('twitch.endPoll', { id: id || '' }),
    TwitchPollArchive: id => call('twitch.endPoll', { id: id || '', archive: true }),
    TwitchPredictionCreate: (title, outcomes, duration = 120) => call('twitch.createPrediction', { title, outcomes, duration }),
    TwitchPredictionResolve: (id, outcome) => call('twitch.resolvePrediction', { id: id || '', outcome: String(outcome) }),
    TwitchPredictionLock: id => call('twitch.lockPrediction', { id: id || '' }),
    TwitchPredictionCancel: id => call('twitch.cancelPrediction', { id: id || '' }),
    TwitchBanUser: (user, reason = '') => { call('twitch.ban', { user, reason }); return true; },
    TwitchTimeoutUser: (user, duration = 600, reason = '') => { call('twitch.timeout', { user, duration, reason }); return true; },
    TwitchUnbanUser: user => { call('twitch.unban', { user }); return true; },
    TwitchDeleteChatMessage: msgId => { call('twitch.deleteMessage', { msgId }); return true; },
    TwitchClearChatMessages: () => { call('twitch.clearChat', {}); return true; },
    TwitchEmoteOnly: (on = true) => call('twitch.chatSettings', { emoteOnly: !!on }),
    TwitchSubscriberOnly: (on = true) => call('twitch.chatSettings', { subscriberOnly: !!on }),
    TwitchSlowMode: (seconds = 30) => call('twitch.chatSettings', { slowMode: seconds }),
    TwitchFollowerMode: (minutes = 0) => call('twitch.chatSettings', { followerMode: minutes === false ? false : minutes }),
    TwitchAddVip: user => { call('twitch.addVip', { user }); return true; },
    TwitchRemoveVip: user => { call('twitch.removeVip', { user }); return true; },
    TwitchAddModerator: user => { call('twitch.addModerator', { user }); return true; },
    TwitchRemoveModerator: user => { call('twitch.removeModerator', { user }); return true; },
    TwitchRunCommercial: (length = 60) => call('twitch.runAd', { length }),
    TwitchStartRaid: user => call('twitch.raid', { user }),
    TwitchCancelRaid: () => call('twitch.cancelRaid', {}),
    CreateClip: () => call('twitch.createClip', {}),
    CreateStreamMarker: description => call('twitch.createMarker', { description: description || '' }),

    // Punkte (Zuschauerpunkte des Servers)
    GetPoints: user => (call('points.get', { user }) || {}).points || 0,
    AddPoints: (user, amount) => call('points.add', { user, amount }).points,
    RemovePoints: (user, amount) => call('points.add', { user, amount: -Math.abs(amount) }).points,
    SetPoints: (user, amount) => call('points.set', { user, amount }).points,
    GetTopPoints: (count = 10) => call('points.top', { count }),

    // Zitate
    AddQuote: (text, author = '') => call('quotes.add', { text, author }),
    GetQuote: id => call('quotes.get', { id }),
    GetRandomQuote: () => call('quotes.random', {}),
    DeleteQuote: id => call('quotes.delete', { id }),

    // Discord
    DiscordPostTextToWebhook: (webhookUrl, content, username, avatarUrl) => { call('discord.send', { webhook: webhookUrl, content, username: username || '', avatarUrl: avatarUrl || '' }); return true; },
    DiscordSend: params => call('discord.send', params || {}),

    // Nutzergruppen (wie Streamer.bot: (user, platform, group) oder kurz (user, group))
    AddUserToGroup: (user, a, b) => call('groups.add', { user, group: b === undefined ? a : b }),
    RemoveUserFromGroup: (user, a, b) => call('groups.remove', { user, group: b === undefined ? a : b }),
    UserInGroup: (user, a, b) => !!call('groups.has', { user, group: b === undefined ? a : b }),
    UsersInGroup: group => call('groups.members', { group }),
    GetGroups: () => call('groups.list', {}).map(g => g.name),
    ClearUsersFromGroup: group => call('groups.delete', { group }),

    // Sounds (über das Sound-Overlay in OBS)
    PlaySound: (file, volume = 1.0, finishBeforeContinuing = false) => call('sound.play', { file, volume, wait: !!finishBeforeContinuing }),
    StopAllSounds: () => call('sound.stop', {}),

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
