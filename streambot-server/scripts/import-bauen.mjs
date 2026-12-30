// Baut areadox-overlays.json aus den Skripten in diesem Ordner.
// Aufruf: node scripts/import-bauen.mjs
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const dir = dirname(fileURLToPath(import.meta.url));
const code = f => readFileSync(join(dir, f), 'utf8');
const script = (name, file) => [{ id: '00000000-0000-4000-8000-' + name, type: 'script', name: file, code: code(file) }];

const data = {
  format: 'streambot-server',
  version: 1,
  actions: [
    {
      id: '11111111-0000-4000-8000-000000000001', name: 'Alerts speichern', group: 'areadox', enabled: true,
      triggers: [], subActions: script('000000000001', 'alerts-speichern.js'),
    },
    {
      id: '11111111-0000-4000-8000-000000000002', name: 'Alerts Chat', group: 'areadox', enabled: true,
      triggers: [
        ...['Follow', 'Sub', 'ReSub', 'GiftSub', 'GiftBomb', 'Cheer', 'Raid'].map((t, i) => ({ id: `22222222-0000-4000-8000-00000000000${i}`, type: 'Twitch.' + t })),
        // Spenden-Trigger des Simulat-Streamers
        ...['StreamElements.Tip', 'Streamlabs.Donation', 'Kofi.Donation', 'Kofi.Subscription', 'Kofi.Resubscription', 'Kofi.ShopOrder', 'PayPal.Donation']
          .map((t, i) => ({ id: `22222222-0000-4000-8000-0000000001${String(i).padStart(2, '0')}`, type: t })),
        ...['Kick.Follow', 'Kick.Subscription', 'Kick.Resubscription', 'Kick.GiftSubscription', 'Kick.MassGiftSubscription',
          'YouTube.NewSponsor', 'YouTube.MemberMileStone', 'YouTube.MembershipGift', 'YouTube.SuperChat', 'YouTube.SuperSticker']
          .map((t, i) => ({ id: `22222222-0000-4000-8000-0000000002${String(i).padStart(2, '0')}`, type: t })),
      ],
      subActions: script('000000000002', 'alerts-chat.js'),
    },
    {
      id: '11111111-0000-4000-8000-000000000003', name: 'Shoutout', group: 'areadox', enabled: true,
      triggers: [
        { id: '22222222-0000-4000-8000-000000000010', type: 'Command.Triggered', filter: { commandName: 'Shoutout' } },
        { id: '22222222-0000-4000-8000-000000000011', type: 'Twitch.FirstWord' },
        { id: '22222222-0000-4000-8000-000000000012', type: 'Twitch.Raid' },
      ],
      subActions: script('000000000003', 'shoutout.js'),
    },
    {
      id: '11111111-0000-4000-8000-000000000004', name: 'Werbung speichern', group: 'areadox', enabled: true,
      triggers: [], subActions: script('000000000004', 'werbung-speichern.js'),
    },
    {
      id: '11111111-0000-4000-8000-000000000005', name: 'Subathon Bus', group: 'areadox', enabled: true,
      triggers: [], subActions: script('000000000005', 'subathon-bus.js'),
    },
    {
      id: '11111111-0000-4000-8000-000000000006', name: 'Soundboard', group: 'areadox', enabled: true,
      triggers: [
        { id: '22222222-0000-4000-8000-000000000060', type: 'Twitch.ChatMessage', filter: { message: 're:^\\s*!' } },
        { id: '22222222-0000-4000-8000-000000000061', type: 'Twitch.RewardRedemption' },
        { id: '22222222-0000-4000-8000-000000000062', type: 'YouTube.Message', filter: { message: 're:^\\s*!' } },
        { id: '22222222-0000-4000-8000-000000000063', type: 'Kick.ChatMessage', filter: { message: 're:^\\s*!' } },
      ],
      subActions: script('000000000006', 'soundboard.js'),
    },
    {
      id: '11111111-0000-4000-8000-000000000007', name: 'Alerts Eigene', group: 'areadox', enabled: true,
      triggers: [
        { id: '22222222-0000-4000-8000-000000000070', type: 'Twitch.ChatMessage', filter: { message: 're:^\\s*!' } },
        { id: '22222222-0000-4000-8000-000000000071', type: 'Twitch.RewardRedemption' },
        { id: '22222222-0000-4000-8000-000000000072', type: 'Twitch.FirstWord' },
        { id: '22222222-0000-4000-8000-000000000073', type: 'YouTube.Message', filter: { message: 're:^\\s*!' } },
        { id: '22222222-0000-4000-8000-000000000074', type: 'Kick.ChatMessage', filter: { message: 're:^\\s*!' } },
      ],
      subActions: script('000000000007', 'alerts-eigene.js'),
    },
    {
      id: '11111111-0000-4000-8000-000000000008', name: 'VIP Begrüßung', group: 'areadox', enabled: true,
      triggers: [{ id: '22222222-0000-4000-8000-000000000080', type: 'Twitch.FirstWord' }],
      subActions: script('000000000008', 'vip-begruessung.js'),
    },
    {
      id: '11111111-0000-4000-8000-000000000009', name: 'Roulette', group: 'areadox', enabled: true, queue: 'Roulette',
      triggers: [
        { id: '22222222-0000-4000-8000-000000000090', type: 'Command.Triggered', filter: { commandName: 'Roulette' } },
        { id: '22222222-0000-4000-8000-000000000091', type: 'Timer.Elapsed', filter: { timerName: 're:^Roulette' } },
        { id: '22222222-0000-4000-8000-000000000092', type: 'Twitch.RewardRedemption' },
      ],
      subActions: script('000000000009', 'roulette.js'),
    },
    {
      // ohne Warteschlange: Einsatz prüfen und buchen geht sofort, nur das Zeigen läuft nacheinander
      id: '11111111-0000-4000-8000-000000000010', name: 'Spielautomat', group: 'areadox', enabled: true,
      triggers: [{ id: '22222222-0000-4000-8000-000000000095', type: 'Command.Triggered', filter: { commandName: 'Spielautomat' } }],
      subActions: script('000000000010', 'spielautomat.js'),
    },
    {
      id: '11111111-0000-4000-8000-000000000011', name: 'Spielautomat Runde', group: 'areadox', enabled: true, queue: 'Spielautomat',
      triggers: [], subActions: script('000000000011', 'spielautomat-runde.js'),
    },
  ],
  commands: [
    {
      id: '33333333-0000-4000-8000-000000000001', name: 'Shoutout', enabled: true, commands: ['!so', '!shoutout'],
      mode: 'startsWith', permission: 'moderator', globalCooldown: 5, userCooldown: 0,
    },
    {
      id: '33333333-0000-4000-8000-000000000002', name: 'Roulette', enabled: true, commands: ['!roulette'],
      mode: 'startsWith', permission: 'moderator', globalCooldown: 30, userCooldown: 0,
    },
    {
      id: '33333333-0000-4000-8000-000000000003', name: 'Spielautomat', enabled: true, commands: ['!slot'],
      mode: 'startsWith', permission: 'everyone', globalCooldown: 0, userCooldown: 30,
    },
  ],
  timers: [],
};
writeFileSync(join(dir, 'areadox-overlays.json'), JSON.stringify(data, null, 2) + '\n');
console.log('areadox-overlays.json geschrieben');
