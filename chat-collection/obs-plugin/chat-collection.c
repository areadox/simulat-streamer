/*
 * Chat Collection – OBS-Plugin (Windows x64)
 *
 * - startet Chat Collection (server.exe) unsichtbar beim Laden von OBS und startet ihn
 *   nach einem Port-Wechsel neu; der Server beendet sich selbst, wenn OBS endet
 * - Menü "Werkzeuge": Programmfenster öffnen, Overlay-Quelle in die aktuelle Szene einfügen
 * - legt einmalig ein Browser-Dock "Chat Collection" an
 *
 * Daten liegen in %APPDATA%\ChatCollection\daten (Programmordner von OBS ist schreibgeschützt).
 * Nur C-Schnittstellen von libobs/obs-frontend-api, daher mit mingw-w64 baubar.
 */
#include <obs-module.h>
#include <obs-frontend-api.h>
#include <util/config-file.h>
#include <windows.h>
#include <stdio.h>
#include <string.h>

OBS_DECLARE_MODULE()

#define PLUGIN_VERSION "0.0.10"
#define OVERLAY_NAME "Chat Collection Overlay"

static wchar_t g_plugin_dir[MAX_PATH]; /* ...\data\obs-plugins\chat-collection */
static wchar_t g_base_dir[MAX_PATH];   /* %APPDATA%\ChatCollection */
static HANDLE g_server = NULL;
static HANDLE g_watch = NULL;
static volatile LONG g_unloading = 0;

const char *obs_module_name(void) { return "Chat Collection"; }
const char *obs_module_description(void) { return "Sammelspiel für den Twitch-Chat"; }

/* ------------------------------------------------------------------ Hilfen */
static void utf8_to_wide(const char *s, wchar_t *out, int n)
{
	MultiByteToWideChar(CP_UTF8, 0, s, -1, out, n);
}

static int read_port(void)
{
	wchar_t path[MAX_PATH];
	_snwprintf(path, MAX_PATH, L"%ls\\daten\\einstellungen.json", g_base_dir);
	FILE *f = _wfopen(path, L"rb");
	if (!f)
		return 3456;
	char buf[8192];
	size_t n = fread(buf, 1, sizeof(buf) - 1, f);
	fclose(f);
	buf[n] = 0;
	char *p = strstr(buf, "\"port\"");
	if (!p)
		return 3456;
	p = strchr(p, ':');
	int port = p ? atoi(p + 1) : 0;
	return (port >= 1024 && port <= 65535) ? port : 3456;
}

/* ------------------------------------------------------------------ Server */
static bool start_server(void)
{
	wchar_t exe[MAX_PATH], cmd[2048];
	_snwprintf(exe, MAX_PATH, L"%ls\\programm\\server.exe", g_plugin_dir);
	_snwprintf(cmd, 2048, L"\"%ls\" --basis \"%ls\" --ohne-fenster --eltern-pid %lu", exe, g_base_dir,
		   GetCurrentProcessId());
	STARTUPINFOW si = {sizeof(si)};
	PROCESS_INFORMATION pi = {0};
	if (!CreateProcessW(exe, cmd, NULL, NULL, FALSE, CREATE_NO_WINDOW, NULL, g_base_dir, &si, &pi)) {
		blog(LOG_WARNING, "[chat-collection] server.exe konnte nicht gestartet werden (Fehler %lu)",
		     GetLastError());
		return false;
	}
	CloseHandle(pi.hThread);
	if (g_server)
		CloseHandle(g_server);
	g_server = pi.hProcess;
	blog(LOG_INFO, "[chat-collection] Server gestartet (PID %lu)", pi.dwProcessId);
	return true;
}

/* Beobachtet den Server: Exit-Code 3 = Neustart gewünscht (z. B. neuer Port) */
static DWORD WINAPI watch_thread(LPVOID arg)
{
	(void)arg;
	while (!g_unloading && g_server) {
		if (WaitForSingleObject(g_server, 500) != WAIT_OBJECT_0)
			continue;
		DWORD code = 0;
		GetExitCodeProcess(g_server, &code);
		if (g_unloading)
			break;
		if (code == 3) {
			blog(LOG_INFO, "[chat-collection] Neustart des Servers");
			Sleep(300);
			if (!start_server())
				break;
		} else {
			blog(LOG_INFO, "[chat-collection] Server beendet (Code %lu)", code);
			break;
		}
	}
	return 0;
}

/* ------------------------------------------------------------------ Menü */
static void open_page(const wchar_t *page)
{
	wchar_t exe[MAX_PATH], params[1024];
	_snwprintf(exe, MAX_PATH, L"%ls\\ChatCollection.exe", g_plugin_dir);
	_snwprintf(params, 1024, L"--basis \"%ls\" --seite %ls", g_base_dir, page);
	/* Läuft der Server nicht (mehr), zuerst starten */
	if (!g_server || WaitForSingleObject(g_server, 0) == WAIT_OBJECT_0) {
		start_server();
		Sleep(800);
	}
	ShellExecuteW(NULL, L"open", exe, params, g_plugin_dir, SW_SHOWNORMAL);
}

static void open_window(void *data)
{
	(void)data;
	open_page(L"/app");
}

static void open_help(void *data)
{
	(void)data;
	open_page(L"/hilfe");
}

static void add_overlay(void *data)
{
	(void)data;
	char url[128];
	snprintf(url, sizeof(url), "http://127.0.0.1:%d/overlay", read_port());

	obs_data_t *s = obs_data_create();
	obs_data_set_string(s, "url", url);
	obs_data_set_int(s, "width", 1920);
	obs_data_set_int(s, "height", 1080);
	obs_data_set_bool(s, "reroute_audio", true);
	obs_data_set_bool(s, "shutdown", false);

	obs_source_t *src = obs_get_source_by_name(OVERLAY_NAME);
	if (!src)
		src = obs_source_create("browser_source", OVERLAY_NAME, s, NULL);
	else
		obs_source_update(src, s);

	obs_source_t *scene_src = obs_frontend_get_current_scene();
	if (scene_src && src) {
		obs_scene_t *scene = obs_scene_from_source(scene_src);
		if (scene && !obs_scene_find_source(scene, OVERLAY_NAME))
			obs_scene_add(scene, src);
	}
	if (scene_src)
		obs_source_release(scene_src);
	if (src)
		obs_source_release(src);
	obs_data_release(s);
}

/* ------------------------------------------------------------------ Dock
 * OBS speichert eigene Browser-Docks als JSON unter [BasicWindow] ExtraBrowserDocks
 * in user.ini (OBS 33+). Plugins laden vor den Docks, daher erscheint das Dock sofort.
 */
static void ensure_dock(void)
{
	config_t *cfg = obs_frontend_get_user_config();
	if (!cfg)
		return;

	char url[128];
	snprintf(url, sizeof(url), "http://127.0.0.1:%d/dock", read_port());
	const char *cur = config_get_string(cfg, "BasicWindow", "ExtraBrowserDocks");
	if (cur && strstr(cur, "/dock\"") && strstr(cur, "Chat Collection"))
		return; /* schon vorhanden */

	char entry[512];
	snprintf(entry, sizeof(entry),
		 "{\"title\":\"Chat Collection\",\"url\":\"%s\",\"uuid\":\"7f3c2a10-5b8e-4c1d-9a6f-c0ffee000001\"}", url);

	char *out;
	const char *end = cur ? strrchr(cur, ']') : NULL;
	if (!cur || !*cur || !end) {
		out = bzalloc(strlen(entry) + 3);
		sprintf(out, "[%s]", entry);
	} else {
		size_t head = (size_t)(end - cur);
		bool empty = true;
		for (const char *c = cur; c < end; c++)
			if (*c == '{') {
				empty = false;
				break;
			}
		out = bzalloc(head + strlen(entry) + 4);
		memcpy(out, cur, head);
		sprintf(out + head, "%s%s]", empty ? "" : ",", entry);
	}
	config_set_string(cfg, "BasicWindow", "ExtraBrowserDocks", out);
	config_save_safe(cfg, "tmp", NULL);
	bfree(out);
	blog(LOG_INFO, "[chat-collection] Dock eingetragen (%s)", url);
}

/* ------------------------------------------------------------------ Modul */
static void get_plugin_dir(void)
{
	/* Ordner der Plugin-Daten: obs_module_file("") liefert ...\data\obs-plugins\chat-collection\ */
	char *p = obs_module_file("programm/server.exe");
	if (p) {
		utf8_to_wide(p, g_plugin_dir, MAX_PATH);
		bfree(p);
		wchar_t *cut = wcsstr(g_plugin_dir, L"programm/server.exe");
		if (!cut)
			cut = wcsstr(g_plugin_dir, L"programm\\server.exe");
		if (cut)
			*cut = 0;
		size_t n = wcslen(g_plugin_dir);
		while (n && (g_plugin_dir[n - 1] == L'/' || g_plugin_dir[n - 1] == L'\\'))
			g_plugin_dir[--n] = 0;
		for (wchar_t *c = g_plugin_dir; *c; c++)
			if (*c == L'/')
				*c = L'\\';
	}
}

bool obs_module_load(void)
{
	get_plugin_dir();
	if (!g_plugin_dir[0]) {
		blog(LOG_WARNING, "[chat-collection] Plugin-Daten (programm\\server.exe) nicht gefunden");
		return true;
	}
	wchar_t appdata[MAX_PATH];
	if (!GetEnvironmentVariableW(L"APPDATA", appdata, MAX_PATH))
		wcscpy(appdata, g_plugin_dir);
	_snwprintf(g_base_dir, MAX_PATH, L"%ls\\ChatCollection", appdata);
	CreateDirectoryW(g_base_dir, NULL);

	blog(LOG_INFO, "[chat-collection] Version %s geladen", PLUGIN_VERSION);
	if (start_server())
		g_watch = CreateThread(NULL, 0, watch_thread, NULL, 0, NULL);

	obs_frontend_add_tools_menu_item("Chat Collection öffnen", open_window, NULL);
	obs_frontend_add_tools_menu_item("Chat Collection: Overlay-Quelle einfügen", add_overlay, NULL);
	obs_frontend_add_tools_menu_item("Chat Collection: Hilfe", open_help, NULL);
	ensure_dock();
	return true;
}

void obs_module_unload(void)
{
	InterlockedExchange(&g_unloading, 1);
	if (g_watch) {
		WaitForSingleObject(g_watch, 2000);
		CloseHandle(g_watch);
		g_watch = NULL;
	}
	/* Der Server merkt das Ende von OBS selbst (Eltern-PID) und speichert vorher. */
	if (g_server) {
		CloseHandle(g_server);
		g_server = NULL;
	}
}
