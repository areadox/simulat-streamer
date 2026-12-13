// Streamer.bot-Action „Alerts Chat“ für das Alert-Overlay.
// Schreibt bei Follow, Sub, Resub, Gift-Sub, Gift-Bomb, Bits und Raid eine Dankesnachricht in den Chat.
// Die Texte stellst du auf der Einstellseite (alerts-einstellungen.html) ein; beim Speichern landen sie
// als globale Variablen alertChat_follow, alertChat_sub … in Streamer.bot.
//
// Einrichten: Action „Alerts Chat“ anlegen, Sub-Action Core → C# → Execute C# Code, diesen Code
// einfügen, „Compile“ klicken. Dann unter Triggers diese Twitch-Auslöser hinzufügen:
//   Follow, Subscription, Resubscription, Gift Subscription, Gift Bomb, Cheer, Raid
// (jeweils nur für die Alert-Arten, zu denen eine Nachricht kommen soll).
//
// Platzhalter in den Texten: {name} {anzahl} {empfaenger} {stufe}

using System;

public class CPHInline
{
    // true = Nachricht über den Bot-Account schicken (falls in Streamer.bot eingerichtet),
    // sonst über deinen eigenen Account
    private const bool ALS_BOT = true;

    public bool Execute()
    {
        string typ = Typ();
        if (typ == null) return true;

        // Einzelne Gift-Subs aus einer Gift-Bomb nicht extra bedanken – das macht der Gift-Bomb-Text
        if (typ == "giftsub" && Wahr("fromSubBomb")) return true;

        string text = CPH.GetGlobalVar<string>("alertChat_" + typ, true);
        if (string.IsNullOrWhiteSpace(text)) return true;

        string name = Arg("user");
        if (name == "") name = Arg("userName");
        if (Wahr("anonymous")) name = "Anonym";

        string anzahl = "";
        switch (typ)
        {
            case "resub":    anzahl = Erstes("cumulative", "cumulativeMonths", "monthsSubscribed"); break;
            case "giftbomb": anzahl = Erstes("gifts", "total"); break;
            case "cheer":    anzahl = Erstes("bits"); break;
            case "raid":     anzahl = Erstes("viewers", "viewerCount"); break;
        }

        text = text.Replace("{name}", name)
                   .Replace("{anzahl}", anzahl == "" ? "?" : anzahl)
                   .Replace("{empfaenger}", Erstes("recipientUser", "recipientUserName", "recipient"))
                   .Replace("{stufe}", Stufe());

        CPH.SendMessage(text, ALS_BOT);
        return true;
    }

    // Welche Alert-Art hat die Action ausgelöst?
    private string Typ()
    {
        switch (Arg("__source"))
        {
            case "TwitchFollow":   return "follow";
            case "TwitchSub":      return "sub";
            case "TwitchReSub":    return "resub";
            case "TwitchGiftSub":  return "giftsub";
            case "TwitchGiftBomb": return "giftbomb";
            case "TwitchCheer":    return "cheer";
            case "TwitchRaid":     return "raid";
        }
        // Fallback für ältere Streamer.bot-Versionen: an den Argumenten erkennen
        if (args.ContainsKey("viewers")) return "raid";
        if (args.ContainsKey("bits")) return "cheer";
        if (args.ContainsKey("gifts")) return "giftbomb";
        if (args.ContainsKey("recipientUser")) return "giftsub";
        if (args.ContainsKey("cumulative")) return "resub";
        if (args.ContainsKey("tier")) return "sub";
        if (args.ContainsKey("user")) return "follow";
        return null;
    }

    private string Stufe()
    {
        string t = Arg("tier").ToLowerInvariant();
        if (t.Contains("prime")) return "Prime";
        if (t.Contains("3")) return "Tier 3";
        if (t.Contains("2")) return "Tier 2";
        if (t.Contains("1")) return "Tier 1";
        return "";
    }

    private string Erstes(params string[] namen)
    {
        foreach (string n in namen)
        {
            string w = Arg(n);
            if (w != "") return w;
        }
        return "";
    }

    private bool Wahr(string name)
    {
        return Arg(name).ToLowerInvariant() == "true";
    }

    private string Arg(string name)
    {
        object wert;
        if (args.TryGetValue(name, out wert) && wert != null)
            return wert.ToString();
        return "";
    }
}
