// Streamer.bot-Action „Werbung speichern“ für die Einstellseite des Werbe-Overlays.
// Liest und schreibt werbung.json sowie bild.png / rahmen.png / sound.mp3 in werbung/<id>/.
// Schreibt außerdem die Chatnachricht einer Werbung in den Chat, wenn das Overlay sie einblendet.
//
// Einrichten: Action „Werbung speichern“ anlegen (genau dieser Name), Sub-Action
// Core → C# → Execute C# Code, diesen Code einfügen, unten ORDNER anpassen, „Compile“ klicken.
// Die Action braucht keinen Auslöser – die Einstellseite ruft sie über den WebSocket-Server auf.
//
// Aus Sicherheitsgründen schreibt die Action nur in den Ordner ORDNER, nur werbung.json
// und nur die drei erlaubten Dateinamen.

using System;
using System.IO;
using System.Text;

public class CPHInline
{
    // ================== EINSTELLUNG ==================
    // Ordner, in dem werbung.html liegt – Laufwerksbuchstabe oder Netzwerkpfad, z. B.
    // @"X:\meinkanal\werbe-overlay"  oder  @"\\192.168.0.10\overlays\meinkanal\werbe-overlay"
    private const string ORDNER = @"X:\werbe-overlay";
    // =================================================

    private static readonly string[] ERLAUBT = { "bild.png", "rahmen.png", "sound.mp3" };
    private const int MAX_BYTES = 15 * 1024 * 1024;

    public bool Execute()
    {
        string anfrage = Arg("werbungAnfrage");
        string extra = "";
        string fehler = null;

        try
        {
            string modus = Arg("werbungModus");
            if (!Directory.Exists(ORDNER))
                throw new Exception("Ordner nicht gefunden: " + ORDNER + " – bitte in der Action anpassen");
            string werbungDir = Path.Combine(ORDNER, "werbung");

            switch (modus)
            {
                case "lesen":
                {
                    string pfad = Path.Combine(ORDNER, "werbung.json");
                    string json = File.Exists(pfad) ? File.ReadAllText(pfad, Encoding.UTF8) : null;
                    var sb = new StringBuilder("{");
                    if (Directory.Exists(werbungDir))
                    {
                        bool erstes = true;
                        foreach (string d in Directory.GetDirectories(werbungDir))
                        {
                            if (!erstes) sb.Append(',');
                            erstes = false;
                            sb.Append(Str(Path.GetFileName(d))).Append(':').Append(Liste(d));
                        }
                    }
                    sb.Append('}');
                    extra = ",\"json\":" + (json == null ? "null" : Str(json)) + ",\"dateien\":" + sb.ToString();
                    break;
                }

                case "dateien":
                    extra = ",\"dateien\":" + Liste(IdOrdner(Arg("werbungId")));
                    break;

                case "speichern":
                {
                    string json = Arg("werbungJson").Trim();
                    if (!json.StartsWith("{") || !json.EndsWith("}"))
                        throw new Exception("Ungültige Daten");
                    string pfad = Path.Combine(ORDNER, "werbung.json");
                    string tmp = pfad + ".tmp";
                    File.WriteAllText(tmp, json + "\n", new UTF8Encoding(false));
                    File.Copy(tmp, pfad, true);
                    File.Delete(tmp);
                    break;
                }

                case "datei":
                {
                    string d = IdOrdner(Arg("werbungId"));
                    string name = Datei(Arg("werbungDatei"));
                    byte[] daten = Convert.FromBase64String(Arg("werbungDaten"));
                    if (daten.Length > MAX_BYTES) throw new Exception("Datei zu groß (max. 15 MB)");
                    Directory.CreateDirectory(d);
                    File.WriteAllBytes(Path.Combine(d, name), daten);
                    extra = ",\"dateien\":" + Liste(d);
                    break;
                }

                case "loeschen":
                {
                    string d = IdOrdner(Arg("werbungId"));
                    string datei = Path.Combine(d, Datei(Arg("werbungDatei")));
                    if (File.Exists(datei)) File.Delete(datei);
                    extra = ",\"dateien\":" + Liste(d);
                    break;
                }

                case "test":
                {
                    // Werbung sofort im Overlay einblenden (auch wenn sie ausgeschaltet ist)
                    string id = Arg("werbungId");
                    if (!IdOk(id)) throw new Exception("Ungültige ID: " + id);
                    CPH.WebsocketBroadcastJson("{\"areadox\":\"werbung\",\"id\":" + Str(id) + ",\"test\":true}");
                    break;
                }

                case "chat":
                {
                    // Chatnachricht zur Werbung (kommt vom Overlay beim Einblenden)
                    string text = Arg("werbungText").Trim();
                    if (text == "") break;
                    if (text.Length > 480) text = text.Substring(0, 480);
                    CPH.SendMessage(text, true);
                    return true;   // keine Antwort nötig
                }

                case "umbenennen":
                {
                    string alt = IdOrdner(Arg("werbungId"));
                    string neu = IdOrdner(Arg("werbungNeu"));
                    if (Directory.Exists(alt))
                    {
                        if (Directory.Exists(neu)) throw new Exception("Es gibt schon einen Ordner mit dieser ID");
                        Directory.Move(alt, neu);
                    }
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

        string antwort = "{\"areadox\":\"werbung-antwort\",\"anfrage\":" + Str(anfrage)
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

    private string IdOrdner(string id)
    {
        if (!IdOk(id)) throw new Exception("Ungültige ID: " + id);
        return Path.Combine(ORDNER, "werbung", id);
    }

    // nur a–z, 0–9, - und _
    private static bool IdOk(string id)
    {
        if (string.IsNullOrEmpty(id)) return false;
        foreach (char c in id)
        {
            bool ok = (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == '-' || c == '_';
            if (!ok) return false;
        }
        return true;
    }

    private string Datei(string name)
    {
        if (Array.IndexOf(ERLAUBT, name) < 0) throw new Exception("Dateiname nicht erlaubt: " + name);
        return name;
    }

    private string Liste(string ordner)
    {
        var sb = new StringBuilder("[");
        if (Directory.Exists(ordner))
        {
            foreach (string n in ERLAUBT)
            {
                if (!File.Exists(Path.Combine(ordner, n))) continue;
                if (sb.Length > 1) sb.Append(',');
                sb.Append(Str(n));
            }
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
