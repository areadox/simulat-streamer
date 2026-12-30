// Action „Alerts Chat“ für das Alert-Overlay: Dankesnachricht bei Follow, Sub, Resub,
// Gift-Sub, Gift-Bomb, Bits, Raid und Spenden.
//
// Trigger: Twitch.Follow, Twitch.Sub, Twitch.ReSub, Twitch.GiftSub, Twitch.GiftBomb, Twitch.Cheer, Twitch.Raid,
//          Kick.Follow/Subscription/Resubscription/GiftSubscription/MassGiftSubscription,
//          YouTube.NewSponsor/MemberMileStone/MembershipGift/SuperChat/SuperSticker,
//          StreamElements.Tip, Streamlabs.Donation, Kofi.Donation/Subscription/Resubscription/ShopOrder, PayPal.Donation
// Texte kommen von der Einstellseite (globale Variablen alertChat_<art>).
// Platzhalter: {name} {anzahl} {empfaenger} {stufe}
// Copyright (C) 2026 areadox – AGPL-3.0-or-later

const ALS_BOT = true;   // über das Bot-Konto schreiben (falls verbunden)

const arg = n => (args[n] === undefined || args[n] === null ? '' : String(args[n]));
const wahr = n => arg(n).toLowerCase() === 'true';
const erstes = (...namen) => { for (const n of namen) if (arg(n) !== '') return arg(n); return ''; };

function typ() {
  const quelle = arg('__source').replace('.', '');   // „Twitch.Follow“ und „TwitchFollow“
  const map = { TwitchFollow: 'follow', TwitchSub: 'sub', TwitchReSub: 'resub', TwitchGiftSub: 'giftsub', TwitchGiftBomb: 'giftbomb', TwitchCheer: 'cheer', TwitchRaid: 'raid',
    KickFollow: 'follow', KickSubscription: 'sub', KickResubscription: 'resub', KickGiftSubscription: 'giftsub', KickMassGiftSubscription: 'giftbomb',
    YouTubeNewSponsor: 'sub', YouTubeMemberMileStone: 'resub', YouTubeMembershipGift: 'giftbomb', YouTubeSuperChat: 'spende', YouTubeSuperSticker: 'spende' };
  if (map[quelle]) return map[quelle];
  if (/^(StreamElements|Streamlabs|Kofi|PayPal)/.test(quelle) || 'tipAmount' in args || 'donationAmount' in args) return 'spende';
  if ('viewers' in args) return 'raid';
  if ('bits' in args) return 'cheer';
  if ('gifts' in args) return 'giftbomb';
  if ('recipientUser' in args) return 'giftsub';
  if ('cumulative' in args) return 'resub';
  if ('tier' in args) return 'sub';
  if ('user' in args) return 'follow';
  return null;
}

function stufe() {
  const t = arg('tier').toLowerCase();
  if (t.includes('prime')) return 'Prime';
  if (t.includes('3')) return 'Tier 3';
  if (t.includes('2')) return 'Tier 2';
  if (t.includes('1')) return 'Tier 1';
  return '';
}

function execute() {
  const t = typ();
  if (!t) return true;
  if (t === 'giftsub' && wahr('fromSubBomb')) return true;   // macht der Gift-Bomb-Text

  let text = CPH.GetGlobalVar('alertChat_' + t, true);
  if (!text || !String(text).trim()) return true;

  let name = arg('user') || arg('userName');
  if (wahr('anonymous')) name = 'Anonym';

  let anzahl = '';
  if (t === 'resub') anzahl = erstes('cumulative', 'cumulativeMonths', 'monthsSubscribed');
  if (t === 'giftbomb') anzahl = erstes('gifts', 'total');
  if (t === 'cheer') anzahl = erstes('bits');
  if (t === 'raid') anzahl = erstes('viewers', 'viewerCount');
  if (t === 'spende') {
    anzahl = erstes('formattedAmount', 'donationFormattedAmount');
    if (!anzahl) anzahl = (erstes('tipAmount', 'donationAmount', 'amount') + ' ' + erstes('tipCurrency', 'donationCurrency', 'currency')).trim();
    name = erstes('user', 'tipUsername', 'donationFrom', 'from') || 'Anonym';
  }

  text = String(text)
    .split('{name}').join(name)
    .split('{anzahl}').join(anzahl || '?')
    .split('{empfaenger}').join(erstes('recipientUser', 'recipientUserName', 'recipient'))
    .split('{stufe}').join(stufe());

  CPH.SendMessage(text, ALS_BOT);
  return true;
}
