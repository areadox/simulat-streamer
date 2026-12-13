// Streamer.bot-Action „Werbung speichern“ für die Einstellseite des Werbe-Overlays.
// Liest und schreibt werbung.json sowie bild.png / rahmen.png / sound.mp3 in werbung/<id>/.
//
// Einrichten: Action „Werbung speichern“ anlegen (genau dieser Name), Sub-Action
// Core → C# → Execute C# Code, diesen Code einfügen, unten ORDNER anpassen, „Compile“ klicken.
// Die Action braucht keinen Auslöser – die Einstellseite ruft sie über den WebSocket-Server auf.
//
// Aus Sicherheitsgründen schreibt die Action nur in den Ordner ORDNER, nur werbung.json
// und nur die drei erlaubten Dateinamen.

using System;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;

public class CPHInline
{
    // ================== EINSTELLUNG ==================
    // Ordner, in dem werbung.html liegt – Laufwerksbuchstabe oder Netzwerkpfad, z. B.
    // @"X:\meinkanal\werbe-overlay"  oder  @"\\192.168.0.10\overlays\meinkanal\werbe-overlay"
    private const string ORDNER = @"X:\werbe-overlay";
    // =================================================

    private static readonly string[] ERLAUBT = { "bild.png", "rahmen.png", "sound.mp3" };
    private static readonly Regex ID_OK = new Regex("^[a-z0-9_-]+$");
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
                    extra = ",\"json\":" + (json == null ? "null" : Str(json)) + ",\"dateien\":" + sb;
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
        return CPH.TryGetArg(name, out wert) && wert != null ? wert.ToString() : "";
    }

    private string IdOrdner(string id)
    {
        if (!ID_OK.IsMatch(id ?? "")) throw new Exception("Ungültige ID: " + id);
        return Path.Combine(ORDNER, "werbung", id);
    }

    private string Datei(string name)
    {
        if (!ERLAUBT.Contains(name)) throw new Exception("Dateiname nicht erlaubt: " + name);
        return name;
    }

    private string Liste(string ordner)
    {
        var namen = Directory.Exists(ordner)
            ? ERLAUBT.Where(n => File.Exists(Path.Combine(ordner, n))).Select(Str)
            : Enumerable.Empty<string>();
        return "[" + string.Join(",", namen) + "]";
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
                    if (c < 0x20) sb.Append("\\u").Append(((int)c).ToString("x4"));
                    else sb.Append(c);
                    break;
            }
        }
        return sb.Append('"').ToString();
    }
}
