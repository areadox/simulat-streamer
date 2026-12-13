using System;
using System.Collections.Generic;
using Newtonsoft.Json;
 
// Streamer.bot – Sub-Action "Core > C# > Execute C# Code" in der Action "Shoutout"
// Die Action wird auf drei Wegen gestartet:
//   1) Befehl !so / !shoutout          -> Daten ans Overlay schicken
//   2) Twitch > Chat > First Words      -> dasselbe automatisch für bekannte Streamer
//      Twitch > Raid                    -> dasselbe automatisch für JEDEN Raider
//   3) vom Overlay selbst (soModus)     -> sobald die Karte in der Gaming-Szene
//                                          erscheint: Chat-Nachricht + Twitch-Shoutout
//
// Sounds: einfach "sounds\<loginname>.mp3" neben die shoutout.html legen.
//
// Copyright (C) 2026 areadox – GPL-3.0-or-later, siehe LICENSE
public class CPHInline
{
    // ===== Bekannte Streamer: Login-Name -> eigener Text ("" = kein Text) =====
    static readonly Dictionary<string, string> Bekannte =
        new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase)
    {
        // Beispiele – durch deine eigenen Freunde ersetzen:
        { "beispielkanal", "Mein Lieblings-Streamer!" },
        { "nochjemand",    "" },
    };
 
    // ===== Was soll passieren, wenn die Karte erscheint? =====
    const bool ChatNachricht  = true;  // Nachricht mit Link in den Chat
    const bool TwitchShoutout = true;  // offizieller Twitch-Shoutout (/shoutout)
 
    public bool Execute()
    {
        // ---------- 3) Rückmeldung vom Overlay: Karte ist gerade erschienen ----------
        if (args.ContainsKey("soModus"))
        {
            string l = args.TryGetValue("soLogin", out var a) ? a?.ToString() : "";
            string n = args.TryGetValue("soName",  out var b) ? b?.ToString() : l;
            string g = args.TryGetValue("soSpiel", out var c) ? c?.ToString() : "";
            if (string.IsNullOrWhiteSpace(l)) return false;
 
            if (ChatNachricht)
            {
                string spielText = string.IsNullOrWhiteSpace(g) ? "" : $" – zuletzt gespielt: {g}";
                CPH.SendMessage($"Schaut unbedingt bei {n} vorbei: https://twitch.tv/{l}{spielText}");
            }
            if (TwitchShoutout)
                CPH.TwitchSendShoutoutByLogin(l);
            return true;
        }
 
        // ---------- 1) und 2): Daten holen und ans Overlay schicken ----------
        bool istBefehl = args.ContainsKey("command");
        bool istRaid = args.ContainsKey("viewers")
            || (args.TryGetValue("__source", out var quelle) && quelle?.ToString() == "TwitchRaid");
        string login = null;
 
        if (istBefehl)
        {
            if (args.TryGetValue("input0", out var eingabe)) login = eingabe?.ToString();
            if (string.IsNullOrWhiteSpace(login))
            {
                CPH.SendMessage("Benutzung: !so @streamername");
                return false;
            }
        }
        else
        {
            if (args.TryGetValue("userName", out var u)) login = u?.ToString();
        }
 
        if (string.IsNullOrWhiteSpace(login)) return false;
        login = login.Trim().TrimStart('@').ToLower();
 
        // Automatischer Modus (First Words): nur für bekannte Streamer – Raider bekommen immer einen Shoutout
        if (!istBefehl && !istRaid && !Bekannte.ContainsKey(login)) return true;
 
        var info = CPH.TwitchGetExtendedUserInfoByLogin(login);
        if (info == null)
        {
            if (istBefehl) CPH.SendMessage($"Streamer \"{login}\" wurde nicht gefunden.");
            return false;
        }
 
        Bekannte.TryGetValue(login, out var notiz);
 
        var daten = new
        {
            typ    = "areadox-so",
            login  = info.UserLogin,
            name   = info.UserName,
            avatar = info.ProfileImageUrl,
            spiel  = info.Game ?? "",
            notiz  = notiz ?? ""
        };
        CPH.WebsocketBroadcastJson(JsonConvert.SerializeObject(daten));
        return true;
    }
}