// Streamer.bot-Action „Alerts speichern“ für die Einstellseite des Alert-Overlays (follow-alert.html).
// Liest und schreibt alerts.json, listet die Sounds im Sound-Ordner, nimmt neue Sounds entgegen,
// speichert eigene Bilder (alerts\<art>\bild.png, rahmen.png) und kann einen Test-Alert im Overlay auslösen. Beim Speichern legt sie außerdem die Chatnachrichten
// als globale Variablen alertChat_<art> ab – die liest die Action „Alerts Chat“.
//
// Einrichten: Action „Alerts speichern“ anlegen (genau dieser Name), Sub-Action
// Core → C# → Execute C# Code, diesen Code einfügen, unten ORDNER und SOUNDORDNER anpassen,
// „Compile“ klicken. Die Action braucht keinen Auslöser – die Einstellseite ruft sie über den
// WebSocket-Server auf.
//
// Aus Sicherheitsgründen schreibt die Action nur alerts.json in ORDNER, bild.png und rahmen.png in
// ORDNER\alerts\<art> und nur Audiodateien (.mp3, .wav, .ogg) in SOUNDORDNER. Löschen kann sie nur
// bild.png und rahmen.png.

using System;
using System.Collections.Generic;
using System.IO;
using System.Text;

public class CPHInline
{
    // ================== EINSTELLUNG ==================
    // Ordner, in dem follow-alert.html liegt – Laufwerksbuchstabe oder Netzwerkpfad, z. B.
    // @"X:\meinkanal\alert-overlay"  oder  @"\\192.168.0.10\overlays\meinkanal\alert-overlay"
    private const string ORDNER = @"X:\alert-overlay";
    // Ordner mit den Sounddateien. Muss zum Feld „Sound-Ordner“ auf der Einstellseite passen
    // (dort relativ zu follow-alert.html, Standard „sounds/“).
    private const string SOUNDORDNER = @"X:\alert-overlay\sounds";
    // =================================================

    private static readonly string[] ENDUNGEN = { ".mp3", ".wav", ".ogg" };
    private static readonly string[] TYPEN = { "follow", "sub", "resub", "giftsub", "giftbomb", "cheer", "raid", "spende" };
    private static readonly string[] BILDER = { "bild.png", "rahmen.png" };
    private const int MAX_BYTES = 15 * 1024 * 1024;

    public bool Execute()
    {
        string anfrage = Arg("alertAnfrage");
        string extra = "";
        string fehler = null;

        try
        {
            string modus = Arg("alertModus");
            if (!Directory.Exists(ORDNER))
                throw new Exception("Ordner nicht gefunden: " + ORDNER + " – bitte in der Action anpassen");
            string pfad = Path.Combine(ORDNER, "alerts.json");

            switch (modus)
            {
                case "lesen":
                {
                    string json = File.Exists(pfad) ? File.ReadAllText(pfad, Encoding.UTF8) : null;
                    extra = ",\"json\":" + (json == null ? "null" : Str(json)) + ",\"sounds\":" + Sounds();
                    break;
                }

                case "sounds":
                    extra = ",\"sounds\":" + Sounds();
                    break;

                case "speichern":
                {
                    string json = Arg("alertJson").Trim();
                    if (!json.StartsWith("{") || !json.EndsWith("}"))
                        throw new Exception("Ungültige Daten");
                    string tmp = pfad + ".tmp";
                    File.WriteAllText(tmp, json + "\n", new UTF8Encoding(false));
                    File.Copy(tmp, pfad, true);
                    File.Delete(tmp);
                    // Chatnachrichten für die Action „Alerts Chat“ merken
                    foreach (string typ in TYPEN)
                        if (args.ContainsKey("alertChat_" + typ))
                            CPH.SetGlobalVar("alertChat_" + typ, Arg("alertChat_" + typ), true);
                    break;
                }

                case "sound":
                {
                    string name = SoundName(Arg("alertDatei"));
                    byte[] daten = Convert.FromBase64String(Arg("alertDaten"));
                    if (daten.Length > MAX_BYTES) throw new Exception("Datei zu groß (max. 15 MB)");
                    Directory.CreateDirectory(SOUNDORDNER);
                    File.WriteAllBytes(Path.Combine(SOUNDORDNER, name), daten);
                    extra = ",\"datei\":" + Str(name) + ",\"sounds\":" + Sounds();
                    break;
                }

                case "dateien":
                    extra = ",\"dateien\":" + Bilder(Arg("alertTyp"));
                    break;

                case "datei":
                {
                    string ordner = BildOrdner(Arg("alertTyp"));
                    string name = BildDatei(Arg("alertDatei"));
                    byte[] daten = Convert.FromBase64String(Arg("alertDaten"));
                    if (daten.Length > MAX_BYTES) throw new Exception("Datei zu groß (max. 15 MB)");
                    Directory.CreateDirectory(ordner);
                    File.WriteAllBytes(Path.Combine(ordner, name), daten);
                    extra = ",\"dateien\":" + Bilder(Arg("alertTyp"));
                    break;
                }

                case "loeschen":
                {
                    string datei = Path.Combine(BildOrdner(Arg("alertTyp")), BildDatei(Arg("alertDatei")));
                    if (File.Exists(datei)) File.Delete(datei);
                    extra = ",\"dateien\":" + Bilder(Arg("alertTyp"));
                    break;
                }

                case "test":
                {
                    // Alert sofort im Overlay zeigen (auch wenn die Alert-Art ausgeschaltet ist)
                    string typ = Arg("alertTyp");
                    if (Array.IndexOf(TYPEN, typ) < 0) throw new Exception("Unbekannte Alert-Art: " + typ);
                    var sb = new StringBuilder("{\"areadox\":\"alert\",\"test\":true,\"type\":" + Str(typ));
                    sb.Append(",\"user\":").Append(Str(Arg("alertName") == "" ? "TestUser" : Arg("alertName")));
                    int anzahl;
                    if (int.TryParse(Arg("alertAnzahl"), out anzahl)) sb.Append(",\"amount\":").Append(anzahl);
                    if (Arg("alertEmpfaenger") != "") sb.Append(",\"recipient\":").Append(Str(Arg("alertEmpfaenger")));
                    if (Arg("alertStufe") != "") sb.Append(",\"tier\":").Append(Str(Arg("alertStufe")));
                    sb.Append('}');
                    CPH.WebsocketBroadcastJson(sb.ToString());
                    break;
                }

                default:
                    throw new Exception("Unbekannter Modus: " + modus);
            }
        }
        catch (Exception e)
        {
            fehler = e.Message;
        }

        string antwort = "{\"areadox\":\"alerts-antwort\",\"anfrage\":" + Str(anfrage)
            + ",\"ok\":" + (fehler == null ? "true" : "false")
            + (fehler == null ? extra : ",\"fehler\":" + Str(fehler))
            + "}";
        CPH.WebsocketBroadcastJson(antwort);
        return true;
    }

    private string Arg(string name)
    {
        object wert;
        if (args.TryGetValue(name, out wert) && wert != null)
            return wert.ToString();
        return "";
    }

    // nur Buchstaben, Ziffern, Leerzeichen, - _ . und eine erlaubte Endung – kein Pfad
    private static string SoundName(string name)
    {
        name = (name ?? "").Trim();
        if (name == "" || name.Length > 100 || name.StartsWith(".") || name.Contains(".."))
            throw new Exception("Ungültiger Dateiname: " + name);
        foreach (char c in name)
        {
            bool ok = char.IsLetterOrDigit(c) || c == '-' || c == '_' || c == '.' || c == ' ';
            if (!ok) throw new Exception("Ungültiger Dateiname: " + name);
        }
        if (Array.IndexOf(ENDUNGEN, Path.GetExtension(name).ToLowerInvariant()) < 0)
            throw new Exception("Nur .mp3, .wav und .ogg erlaubt");
        return name;
    }

    // eigene Bilder einer Alert-Art: ORDNER\alerts\<art>
    private static string BildOrdner(string typ)
    {
        if (Array.IndexOf(TYPEN, typ) < 0) throw new Exception("Unbekannte Alert-Art: " + typ);
        return Path.Combine(ORDNER, "alerts", typ);
    }

    private static string BildDatei(string name)
    {
        if (Array.IndexOf(BILDER, name) < 0) throw new Exception("Dateiname nicht erlaubt: " + name);
        return name;
    }

    private static string Bilder(string typ)
    {
        string ordner = BildOrdner(typ);
        var sb = new StringBuilder("[");
        bool erstes = true;
        foreach (string name in BILDER)
        {
            if (!File.Exists(Path.Combine(ordner, name))) continue;
            if (!erstes) sb.Append(',');
            sb.Append(Str(name));
            erstes = false;
        }
        return sb.Append(']').ToString();
    }

    private string Sounds()
    {
        var namen = new List<string>();
        if (Directory.Exists(SOUNDORDNER))
            foreach (string f in Directory.GetFiles(SOUNDORDNER))
                if (Array.IndexOf(ENDUNGEN, Path.GetExtension(f).ToLowerInvariant()) >= 0)
                    namen.Add(Path.GetFileName(f));
        namen.Sort(StringComparer.OrdinalIgnoreCase);
        var sb = new StringBuilder("[");
        for (int i = 0; i < namen.Count; i++)
        {
            if (i > 0) sb.Append(',');
            sb.Append(Str(namen[i]));
        }
        return sb.Append(']').ToString();
    }

    // JSON-String mit Escaping
    private static string Str(string s)
    {
        var sb = new StringBuilder("\"");
        foreach (char c in s ?? "")
        {
            switch (c)
            {
                case '"': sb.Append("\\\""); break;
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
