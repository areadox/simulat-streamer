// C#-Hilfen für übersetzte Skripte: "x".TrimStart('@') usw. (Zeichen statt Leerraum entfernen)
(function () {
  const weg = (s, zeichen, vorne, hinten) => {
    const z = zeichen.join('');
    let a = 0, e = s.length;
    if (vorne) while (a < e && z.includes(s[a])) a++;
    if (hinten) while (e > a && z.includes(s[e - 1])) e--;
    return s.slice(a, e);
  };
  for (const [name, v, h] of [['sbTrimStart', 1, 0], ['sbTrimEnd', 0, 1], ['sbTrim', 1, 1]])
    Object.defineProperty(String.prototype, name, { value(...z) { return weg(String(this), z, v, h); }, enumerable: false });
})();

// CPH-Objekt für Skripte – dieselben Namen wie in Streamer.bot (C#), soweit sinnvoll.
(function () {
  const call = (op, params) => {
    if (op === 'discord.send' && __sb_everyone) params = Object.assign({ everyone: true }, params);
    const r = JSON.parse(__sb_call(op, JSON.stringify(params === undefined ? null : params)));
    if (r && r.__error) throw new Error(r.__error);
    return r ? r.value : null;
  };
  // Welche Action schreibt, für die Suche nach doppelten Meldungen (wie von() in doppelt.rs)
  const sagen = (op, params) => {
    const a = (typeof args === 'object' && args) || {};
    return call(op, Object.assign({ __von: { action: a.actionName, actionId: a.actionId, quelle: a.__source, user: a.user, ereignis: a.__ereignis } }, params));
  };
  const text = v => (typeof v === 'string' ? v : JSON.stringify(v));
  // Umwandlung wie bei Streamer.bot: TryGetArg("x", "int") → Zahl oder undefined
  const conv = (v, type) => {
    if (v === undefined || !type || v === null) return v;
    if (type === 'int' || type === 'double') {
      const n = typeof v === 'number' ? v : (type === 'int' ? parseInt(v, 10) : parseFloat(v));
      return isNaN(n) ? undefined : (type === 'int' ? Math.trunc(n) : n);
    }
    if (type === 'bool') {
      if (typeof v === 'boolean') return v;
      const s = String(v).toLowerCase();
      return s === 'true' ? true : s === 'false' ? false : undefined;
    }
    if (type === 'string') return typeof v === 'string' ? v : (typeof v === 'object' ? JSON.stringify(v) : String(v));
    return v;
  };

  const userKey = (kind, user, name) => kind + 'User.' + String(user || '').toLowerCase() + '.' + name;
  const twitchAccount = role => {
    const st = call('twitch.status', {}) || {};
    const a = st[role] || {};
    return { UserId: a.id || '', UserLogin: a.login || '', UserName: a.name || a.login || '', IsConnected: !!a.login };
  };

  // wie System.Random in C#: new Random().Next(1, 7) → 1 … 6
  globalThis.Random = class Random {
    Next(a, b) {
      if (a === undefined) return Math.floor(Math.random() * 2147483647);
      if (b === undefined) { b = a; a = 0; }
      return Math.floor(Math.random() * (b - a)) + a;
    }
    NextDouble() { return Math.random(); }
  };
  const log = level => msg => call('core.log', { message: '[' + __sb_name + '] ' + text(msg), level });

  globalThis.console = { log: log('info'), info: log('info'), warn: log('warn'), error: log('error'), debug: log('debug') };

  globalThis.CPH = {
    // Allgemein
    Call: (op, params) => call(op, params || {}),
    LogInfo: log('info'), LogWarn: log('warn'), LogError: log('error'), LogDebug: log('debug'), LogVerbose: log('debug'),
    Wait: ms => call('core.wait', { ms }),
    Between: (min, max) => Math.floor(Math.random() * (max - min + 1)) + min,
    SetArgument: (name, value) => { args[name] = value; },
    TryGetArg: (name, type) => (Object.prototype.hasOwnProperty.call(args, name) ? conv(args[name], type) : undefined),
    RunAction: (action, runImmediately = true) => { call('core.runAction', { action, args: args, wait: !!runImmediately }); return true; },
    RunActionById: (action, runImmediately = true) => CPH.RunAction(action, runImmediately),
    // Eigene Trigger brauchen hier keine Anmeldung: „Custom.CodeTrigger“ mit dem Namen genügt
    RegisterCustomTrigger: () => true,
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

    // Nutzer-Variablen (wie Streamer.bot; gespeichert als globale Variable „twitchUser.<name>.<variable>“)
    GetTwitchUserVar: (user, name, persisted = true) => call('core.getGlobal', { name: userKey('twitch', user, name), persisted }),
    SetTwitchUserVar: (user, name, value, persisted = true) => call('core.setGlobal', { name: userKey('twitch', user, name), value, persisted }),
    UnsetTwitchUserVar: (user, name, persisted = true) => call('core.unsetGlobal', { name: userKey('twitch', user, name), persisted }),
    GetTwitchUserVarById: (id, name, persisted = true) => call('core.getGlobal', { name: userKey('twitchId', id, name), persisted }),
    SetTwitchUserVarById: (id, name, value, persisted = true) => call('core.setGlobal', { name: userKey('twitchId', id, name), value, persisted }),
    UnsetTwitchUserVarById: (id, name, persisted = true) => call('core.unsetGlobal', { name: userKey('twitchId', id, name), persisted }),

    // Globale Variablen
    GetGlobalVar: (name, persisted = true) => call('core.getGlobal', { name, persisted }),
    SetGlobalVar: (name, value, persisted = true) => call('core.setGlobal', { name, value, persisted }),
    UnsetGlobalVar: (name, persisted = true) => call('core.unsetGlobal', { name, persisted }),

    // WebSocket-Server
    WebsocketBroadcastJson: json => call('core.broadcastJson', { json: text(json) }),
    WebsocketBroadcastString: s => call('core.broadcastJson', { json: String(s) }),

    // Twitch
    // Kam der Auslöser von YouTube oder Kick, geht die Antwort dorthin (wie antwort_op in engine.rs)
    SendMessage: (message, bot = true) => sagen((['youtube', 'kick'].includes(args.chatPlattform) ? args.chatPlattform : 'twitch') + '.sendMessage', { message: String(message), bot: !!bot }),
    SendYouTubeMessage: message => sagen('youtube.sendMessage', { message: String(message) }),
    SendKickMessage: message => sagen('kick.sendMessage', { message: String(message) }),
    SendMessageToAll: message => sagen('chat.sendMessage', { message: String(message) }),
    SendAction: (message, bot = true) => CPH.SendMessage(message, bot),
    TwitchSendShoutoutByLogin: login => call('twitch.shoutout', { login }),
    TwitchGetExtendedUserInfoByLogin: login => call('twitch.getUserInfoByLogin', { login }),
    TwitchGetUserInfoByLogin: login => call('twitch.getUserInfoByLogin', { login }),
    TwitchAnnounce: (message, color) => sagen('twitch.announce', { message, color }),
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
    TwitchGetBroadcaster: () => twitchAccount('broadcaster'),
    TwitchGetBot: () => twitchAccount('bot'),
    CreateStreamMarker: description => call('twitch.createMarker', { description: description || '' }),

    // Kanalpunkte (Ändern/Löschen nur bei Belohnungen, die hier angelegt wurden; reward = ID oder Name)
    TwitchGetRewards: () => call('twitch.rewards', {}),
    CreateReward: (title, cost = 100, prompt = '', enabled = true) => call('twitch.createReward', { title, cost, prompt, enabled }),
    DeleteReward: reward => { call('twitch.deleteReward', { reward: String(reward) }); return true; },
    EnableReward: reward => { call('twitch.updateReward', { reward: String(reward), enabled: true }); return true; },
    DisableReward: reward => { call('twitch.updateReward', { reward: String(reward), enabled: false }); return true; },
    PauseReward: reward => { call('twitch.updateReward', { reward: String(reward), paused: true }); return true; },
    UnPauseReward: reward => { call('twitch.updateReward', { reward: String(reward), paused: false }); return true; },
    UpdateRewardCost: (reward, cost, additive = false) => {
      let neu = Number(cost);
      if (additive) {
        const r = (call('twitch.rewards', {}) || []).find(x => x.id === String(reward) || String(x.title).toLowerCase() === String(reward).toLowerCase());
        neu += r ? Number(r.cost) : 0;
      }
      call('twitch.updateReward', { reward: String(reward), cost: Math.max(1, neu) });
      return true;
    },
    UpdateRewardTitle: (reward, title) => { call('twitch.updateReward', { reward: String(reward), newTitle: title }); return true; },
    UpdateRewardPrompt: (reward, prompt) => { call('twitch.updateReward', { reward: String(reward), prompt }); return true; },
    TwitchRedemptionFulfill: (rewardId, redemptionId) => { call('twitch.fulfillRedemption', { rewardId: rewardId ?? args.rewardId, redemptionId: redemptionId ?? args.redemptionId }); return true; },
    TwitchRedemptionCancel: (rewardId, redemptionId) => { call('twitch.cancelRedemption', { rewardId: rewardId ?? args.rewardId, redemptionId: redemptionId ?? args.redemptionId }); return true; },

    // Punkte (Zuschauerpunkte des Servers)
    GetPoints: user => (call('points.get', { user }) || {}).points || 0,
    AddPoints: (user, amount) => call('points.add', { user, amount }).points,
    RemovePoints: (user, amount) => call('points.add', { user, amount: -Math.abs(amount) }).points,
    // Abziehen nur, wenn genug da ist: { ok, points, name (der Punkte), enabled }
    SpendPoints: (user, amount) => call('points.spend', { user, amount }),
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
    DiscordBotSend: (channel, content) => (call('discord.botSend', typeof channel === 'object' ? channel : { channel, content }) || {}).messageId,
    DiscordAddRole: (user, role) => { call('discord.addRole', { user, role }); return true; },
    DiscordRemoveRole: (user, role) => { call('discord.removeRole', { user, role }); return true; },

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
    ObsIsStreaming: () => !!(call('obs.request', { requestType: 'GetStreamStatus', requestData: {} }) || {}).outputActive,
    ObsIsRecording: () => !!(call('obs.request', { requestType: 'GetRecordStatus', requestData: {} }) || {}).outputActive,
    ObsSetGdiText: (scene, source, text) => call('obs.request', { requestType: 'SetInputSettings', requestData: { inputName: source, inputSettings: { text: String(text) } } }),
    ObsSetMediaSourceFile: (scene, source, file) => call('obs.request', { requestType: 'SetInputSettings', requestData: { inputName: source, inputSettings: { local_file: String(file) } } }),
    ObsSetBrowserSource: (scene, source, url) => call('obs.request', { requestType: 'SetInputSettings', requestData: { inputName: source, inputSettings: { url: String(url) } } }),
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
