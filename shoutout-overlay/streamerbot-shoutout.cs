// Shoutout-Overlay – Code für Streamer.bot (Sub-Action "Execute C# Code")
// Copyright (C) 2026 areadox – GPL-3.0-or-later, siehe LICENSE
//
// Voraussetzung: Davor in derselben Action die Sub-Action
// "Twitch > User > Get User Info for Target" ausführen.
// Der Code schickt die Daten per WebSocket an alle verbundenen Overlays.

using System;
using System.Text;

public class CPHInline
{
    public bool Execute()
    {
        string login  = Arg("targetUserName", Arg("userName", ""));
        string name   = Arg("targetUser", Arg("user", login));
        string avatar = Arg("targetUserProfileImageUrl", "");
        string spiel  = Arg("game", Arg("targetGame", ""));

        if (string.IsNullOrWhiteSpace(login))
        {
            CPH.LogWarn("Shoutout-Overlay: kein Benutzer gefunden");
            return false;
        }

        string json = "{"
            + "\"typ\":\"shoutout\","
            + "\"login\":" + Quote(login) + ","
            + "\"name\":" + Quote(name) + ","
            + "\"avatar\":" + Quote(avatar) + ","
            + "\"spiel\":" + Quote(spiel)
            + "}";

        CPH.WebsocketBroadcastJson(json);
        return true;
    }

    private string Arg(string key, string fallback)
    {
        object v;
        if (args.TryGetValue(key, out v) && v != null && !string.IsNullOrWhiteSpace(v.ToString()))
            return v.ToString().Trim();
        return fallback;
    }

    private static string Quote(string s)
    {
        var sb = new StringBuilder("\"");
        foreach (char c in s ?? "")
        {
            switch (c)
            {
                case '"':  sb.Append("\\\""); break;
                case '\\': sb.Append("\\\\"); break;
                case '\n': sb.Append("\\n"); break;
                case '\r': sb.Append("\\r"); break;
                case '\t': sb.Append("\\t"); break;
                default:
                    if (c < 0x20) sb.AppendFormat("\\u{0:x4}", (int)c);
                    else sb.Append(c);
                    break;
            }
        }
        return sb.Append('"').ToString();
    }
}
