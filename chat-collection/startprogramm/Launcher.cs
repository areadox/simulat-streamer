// Chat Collection – Startprogramm mit eigenem Fenster (Windows, .NET Framework 4.x)
// Startet den Server (programm\server.exe) unsichtbar und zeigt die Oberfläche in einem
// eigenen Fenster über das in Windows eingebaute WebView2 (kein Browserfenster).
using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.IO.Compression;
using System.Net;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text.RegularExpressions;
using System.Threading;
using System.Windows.Forms;

static class Program
{
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern bool SetDllDirectory(string path);

    public static string BaseDir = AppDomain.CurrentDomain.BaseDirectory;
    public static string DataRoot = BaseDir;   // --basis <Ordner>: Daten woanders (z. B. %APPDATA%\ChatCollection beim OBS-Plugin)
    public static string DataDir = Path.Combine(BaseDir, "daten");
    public static string Wv2Dir = Path.Combine(BaseDir, "programm", "webview2");
    public static int Port = 3456;
    public static string StartPage = "/app";
    public static Process Server;

    [STAThread]
    static void Main()
    {
        var args = Environment.GetCommandLineArgs();
        for (int i = 1; i < args.Length - 1; i++)
        {
            if (args[i] == "--seite" && args[i + 1].StartsWith("/")) StartPage = args[i + 1];
            if (args[i] == "--basis") { DataRoot = args[i + 1]; DataDir = Path.Combine(DataRoot, "daten"); Wv2Dir = Path.Combine(DataRoot, "webview2"); }
        }
        bool isNew;
        var mutex = new Mutex(true, "ChatCollection_Fenster_" + BaseDir.GetHashCode(), out isNew);
        var showEvent = new EventWaitHandle(false, EventResetMode.AutoReset, "ChatCollection_Zeigen_" + BaseDir.GetHashCode());
        if (!isNew) { showEvent.Set(); return; }   // läuft schon: vorhandenes Fenster nach vorne holen

        Application.EnableVisualStyles();
        Application.SetCompatibleTextRenderingDefault(false);
        ServicePointManager.SecurityProtocol = (SecurityProtocolType)3072; // TLS 1.2
        ReadPort();

        if (!StartServer()) return;

        var form = new MainForm();
        new Thread(() => { while (true) { showEvent.WaitOne(); try { form.BeginInvoke((Action)form.BringToFrontNow); } catch { } } }) { IsBackground = true }.Start();
        Application.Run(form);
        GC.KeepAlive(mutex);
    }

    // startet programm\server.exe, falls noch kein Server antwortet
    public static bool StartServer()
    {
        ReadPort();
        if (ServerAlive()) return true;
        string exe = Path.Combine(BaseDir, "programm", "server.exe");
        if (!File.Exists(exe)) { MessageBox.Show("programm\\server.exe fehlt. Bitte den Ordner vollständig entpacken.", "Chat Collection"); return false; }
        var psi = new ProcessStartInfo(exe) { UseShellExecute = false, CreateNoWindow = true, WorkingDirectory = DataRoot };
        psi.EnvironmentVariables["EUMEL_BASE_DIR"] = DataRoot;
        psi.EnvironmentVariables["EUMEL_NO_WINDOW"] = "1";
        psi.EnvironmentVariables["EUMEL_PARENT_PID"] = Process.GetCurrentProcess().Id.ToString();
        Server = Process.Start(psi);
        for (int i = 0; i < 100 && !ServerAlive(); i++)
        {
            if (Server.HasExited) { MessageBox.Show("Der Server konnte nicht starten (Port " + Port + " belegt?). Details stehen in daten\\protokoll.txt.", "Chat Collection"); return false; }
            Thread.Sleep(100);
        }
        return true;
    }

    static void ReadPort()
    {
        try
        {
            var m = Regex.Match(File.ReadAllText(Path.Combine(DataDir, "einstellungen.json")), "\"port\"\\s*:\\s*(\\d+)");
            if (m.Success) Port = int.Parse(m.Groups[1].Value);
        }
        catch { }
    }

    public static string Url(string p) { return "http://127.0.0.1:" + Port + p; }

    public static bool ServerAlive()
    {
        try
        {
            var req = (HttpWebRequest)WebRequest.Create(Url("/api/state"));
            req.Timeout = 800; req.Proxy = null;
            using (var res = (HttpWebResponse)req.GetResponse()) return res.StatusCode == HttpStatusCode.OK;
        }
        catch { return false; }
    }

    public static void Quit()
    {
        if (Server == null) return;   // Server wurde nicht von uns gestartet (z. B. vom OBS-Skript): weiterlaufen lassen
        try
        {
            var req = (HttpWebRequest)WebRequest.Create(Url("/api/quit"));
            req.Method = "POST"; req.Timeout = 1500; req.Proxy = null; req.ContentLength = 0;
            using (req.GetResponse()) { }
        }
        catch { }
        try { if (Server != null && !Server.WaitForExit(2000)) Server.Kill(); } catch { }
    }

    // ------------------------------------------------ WebView2-Bausteine (einmalig von nuget.org, Microsoft)
    public static bool EnsureWebView2(Action<string> status)
    {
        string core = Path.Combine(Wv2Dir, "Microsoft.Web.WebView2.Core.dll");
        string wf = Path.Combine(Wv2Dir, "Microsoft.Web.WebView2.WinForms.dll");
        string loader = Path.Combine(Wv2Dir, "WebView2Loader.dll");
        if (File.Exists(core) && File.Exists(wf) && File.Exists(loader)) return true;
        Directory.CreateDirectory(Wv2Dir);
        string pkg = Path.Combine(Wv2Dir, "webview2.zip");
        status("Lade Fenster-Baustein (WebView2, einmalig) …");
        using (var wc = new WebClient()) wc.DownloadFile("https://www.nuget.org/api/v2/package/Microsoft.Web.WebView2", pkg);
        string arch = Environment.Is64BitProcess ? "win-x64" : "win-x86";
        using (var zip = ZipFile.OpenRead(pkg))
        {
            Extract(zip, new[] { "lib/net462/Microsoft.Web.WebView2.Core.dll", "lib/net45/Microsoft.Web.WebView2.Core.dll" }, core);
            Extract(zip, new[] { "lib/net462/Microsoft.Web.WebView2.WinForms.dll", "lib/net45/Microsoft.Web.WebView2.WinForms.dll" }, wf);
            Extract(zip, new[] { "runtimes/" + arch + "/native/WebView2Loader.dll", "build/native/" + (Environment.Is64BitProcess ? "x64" : "x86") + "/WebView2Loader.dll" }, loader);
        }
        try { File.Delete(pkg); } catch { }
        return true;
    }
    static void Extract(ZipArchive zip, string[] names, string target)
    {
        foreach (var n in names)
        {
            var e = zip.GetEntry(n);
            if (e != null) { e.ExtractToFile(target, true); return; }
        }
        throw new FileNotFoundException("Im WebView2-Paket fehlt " + Path.GetFileName(target));
    }

    public static Control CreateWebView(string url)
    {
        SetDllDirectory(Wv2Dir);
        AppDomain.CurrentDomain.AssemblyResolve += (s, a) =>
        {
            string f = Path.Combine(Wv2Dir, new AssemblyName(a.Name).Name + ".dll");
            return File.Exists(f) ? Assembly.LoadFrom(f) : null;
        };
        var core = Assembly.LoadFrom(Path.Combine(Wv2Dir, "Microsoft.Web.WebView2.Core.dll"));
        var wf = Assembly.LoadFrom(Path.Combine(Wv2Dir, "Microsoft.Web.WebView2.WinForms.dll"));
        try { core.GetType("Microsoft.Web.WebView2.Core.CoreWebView2Environment").GetMethod("SetLoaderDllFolderPath").Invoke(null, new object[] { Wv2Dir }); } catch { }
        var wvType = wf.GetType("Microsoft.Web.WebView2.WinForms.WebView2", true);
        var propsType = wf.GetType("Microsoft.Web.WebView2.WinForms.CoreWebView2CreationProperties", true);
        var ctl = (Control)Activator.CreateInstance(wvType);
        var props = Activator.CreateInstance(propsType);
        propsType.GetProperty("UserDataFolder").SetValue(props, Path.Combine(DataDir, "fenster-webview"), null);
        wvType.GetProperty("CreationProperties").SetValue(ctl, props, null);
        try { wvType.GetProperty("DefaultBackgroundColor").SetValue(ctl, Color.FromArgb(31, 30, 36), null); } catch { }
        wvType.GetProperty("Source").SetValue(ctl, new Uri(url), null);
        return ctl;
    }

    public static string WebViewTitle(Control ctl)
    {
        try
        {
            var cw = ctl.GetType().GetProperty("CoreWebView2").GetValue(ctl, null);
            if (cw == null) return null;
            return (string)cw.GetType().GetProperty("DocumentTitle").GetValue(cw, null);
        }
        catch { return null; }
    }

    public static bool WebView2Installed()
    {
        // Prüft, ob die WebView2-Laufzeit vorhanden ist (in Windows 11 immer, in Windows 10 fast immer)
        try
        {
            var core = Assembly.LoadFrom(Path.Combine(Wv2Dir, "Microsoft.Web.WebView2.Core.dll"));
            SetDllDirectory(Wv2Dir);
            var env = core.GetType("Microsoft.Web.WebView2.Core.CoreWebView2Environment");
            var v = env.GetMethod("GetAvailableBrowserVersionString", new Type[] { typeof(string) }).Invoke(null, new object[] { null });
            return !string.IsNullOrEmpty(v as string);
        }
        catch { return false; }
    }
}

class MainForm : Form
{
    Label info;
    Control web;
    System.Windows.Forms.Timer timer;

    public MainForm()
    {
        Text = "Chat Collection";
        Width = 1180; Height = 860;
        StartPosition = FormStartPosition.CenterScreen;
        BackColor = Color.FromArgb(31, 30, 36);
        try { Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath); } catch { }
        info = new Label { Dock = DockStyle.Fill, TextAlign = ContentAlignment.MiddleCenter, ForeColor = Color.FromArgb(255, 212, 107), Font = new Font("Segoe UI", 12f), Text = "Starte …" };
        Controls.Add(info);
        Shown += (s, e) => Init();
        FormClosing += (s, e) => { if (timer != null) timer.Stop(); Program.Quit(); };
        timer = new System.Windows.Forms.Timer { Interval = 1000 };
        timer.Tick += (s, e) => Tick();
        timer.Start();
    }

    void Status(string t) { info.Text = t; info.Refresh(); }

    void Init()
    {
        try
        {
            Program.EnsureWebView2(Status);
            if (!Program.WebView2Installed()) throw new Exception("Die WebView2-Laufzeit von Microsoft ist nicht installiert.");
            web = Program.CreateWebView(Program.Url(Program.StartPage.StartsWith("/") ? Program.StartPage : "/app"));
            web.Dock = DockStyle.Fill;
            Controls.Add(web);
            web.BringToFront();
            info.Visible = false;
        }
        catch (Exception ex)
        {
            ShowFallback(ex.Message);
        }
    }

    void ShowFallback(string why)
    {
        info.Dock = DockStyle.Top; info.Height = 140;
        info.Text = "Das eingebaute Fenster ist nicht verfügbar:\n" + why + "\n\nDas Programm läuft trotzdem. Die Oberfläche kannst du im Browser öffnen.";
        var open = new Button { Text = "Im Browser öffnen", Width = 200, Height = 40, Left = 40, Top = 170, ForeColor = Color.Black, BackColor = Color.WhiteSmoke };
        open.Click += (s, e) => Process.Start(Program.Url("/app"));
        var quit = new Button { Text = "Beenden", Width = 140, Height = 40, Left = 260, Top = 170, ForeColor = Color.Black, BackColor = Color.WhiteSmoke };
        quit.Click += (s, e) => Close();
        Controls.Add(open); Controls.Add(quit);
        Width = 560; Height = 300;
    }

    void Tick()
    {
        // Server beendet (z. B. über „Beenden“ im Fenster) → Fenster schließen
        if (Program.Server != null && Program.Server.HasExited)
        {
            int code = 0; try { code = Program.Server.ExitCode; } catch { }
            if (code == 3)
            {
                // Neustart gewünscht (z. B. neuer Port)
                timer.Stop();
                if (!Program.StartServer()) { Close(); return; }
                if (web != null) { try { web.GetType().GetProperty("Source").SetValue(web, new Uri(Program.Url("/app")), null); } catch { } }
                timer.Start();
                return;
            }
            timer.Stop(); Close();
        }
    }

    public void BringToFrontNow()
    {
        if (WindowState == FormWindowState.Minimized) WindowState = FormWindowState.Normal;
        Activate(); TopMost = true; TopMost = false;
    }
}
