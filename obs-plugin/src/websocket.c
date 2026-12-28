/*
Simulat-Streamer Multistream – obs-websocket-Vendor „streambot“. Darüber stellt der Server
das Plugin ein, startet/stoppt es und meldet den Zustand der Ziele fürs Dock.
Copyright (C) 2026 areadox – GPL-2.0-or-later (siehe plugin-main.c)
*/

#include <stdio.h>
#include <string.h>
#include <util/platform.h>
#include "intern.h"
#include "obs-websocket-api.h"

static obs_websocket_vendor vendor = NULL;
/* letzte Meldung des Servers (JSON) und wann sie kam */
static char *server_json = NULL;
static uint64_t server_zeit = 0;
/* Chat-Reiter: Nummer des letzten Eintrags, den das Dock hat, und aus welchem Lauf des Servers */
static long long chat_stand = 0;
static char chat_lauf[64] = "";

static void ws_einstellen(obs_data_t *req, obs_data_t *res, void *p)
{
	UNUSED_PARAMETER(p);
	obs_data_set_bool(res, "ok", einstellungen_vom_server(req));
}

static void ws_status(obs_data_t *req, obs_data_t *res, void *p)
{
	UNUSED_PARAMETER(req);
	UNUSED_PARAMETER(p);
	char fehler[512];
	sb_ms_fehler(fehler, sizeof(fehler));
	obs_data_set_string(res, "version", PLUGIN_VERSION);
	schluessel_nennen(res);
	obs_data_set_bool(res, "aktiv", ausgabe_aktiv());
	obs_data_set_bool(res, "verbindet", sb_ms_verbindet());
	obs_data_set_bool(res, "urlGesetzt", sb_ms_eingestellt());
	obs_data_set_int(res, "spuren", cfg.spuren);
	obs_data_set_bool(res, "mitStream", cfg.mit_stream);
	obs_data_set_string(res, "fehler", fehler);
	obs_data_set_bool(res, "test", ausgabe_test());
}

static void ws_melden(obs_data_t *req, obs_data_t *res, void *p)
{
	UNUSED_PARAMETER(p);
	const char *json = obs_data_get_json(req);
	pthread_mutex_lock(&sb_sperre);
	bfree(server_json);
	server_json = bstrdup(json ? json : "");
	server_zeit = os_gettime_ns();
	pthread_mutex_unlock(&sb_sperre);
	/* Der Server schickt seine Meldungen für das Dock in dieser Sprache */
	obs_data_set_string(res, "sprache", TXT("de", "en"));
	obs_data_set_bool(res, "ok", true);
}

/* Raid-Fenster: kommt im websocket-Thread an, gezeigt wird es im UI-Thread */
static void raid_fenster_ui(void *p)
{
	char *json = p;
	sb_raid_fenster_zeigen(json);
	bfree(json);
}

static void ws_raid_fenster(obs_data_t *req, obs_data_t *res, void *p)
{
	UNUSED_PARAMETER(p);
	const char *json = obs_data_get_json(req);
	obs_queue_task(OBS_TASK_UI, raid_fenster_ui, bstrdup(json ? json : "{}"), false);
	obs_data_set_bool(res, "ok", true);
}

/* Chat vom Server: {lauf, von, bis, liste, kanaele, bilder}. Der Server schickt alles nach Nummer `von`;
   die Antwort sagt ihm, bis wohin das Dock nun alles hat. */
static void chat_ui(void *p)
{
	char *json = p;
	sb_dock_chat(json);
	bfree(json);
}

static void ws_chat(obs_data_t *req, obs_data_t *res, void *p)
{
	UNUSED_PARAMETER(p);
	const bool an = cfg.mit_chat;
	const char *lauf = obs_data_get_string(req, "lauf");
	pthread_mutex_lock(&sb_sperre);
	if (an) {
		const bool neu = strcmp(chat_lauf, lauf) != 0;
		if (neu) {
			chat_stand = 0;
			snprintf(chat_lauf, sizeof(chat_lauf), "%s", lauf);
		}
		obs_data_set_bool(req, "neu", neu);
		obs_data_set_int(req, "ab", chat_stand);
		if (obs_data_get_int(req, "von") > chat_stand) {
			/* dazwischen fehlt etwas (OBS war neu gestartet): lieber alles noch einmal */
			obs_data_erase(req, "liste");
		} else if (obs_data_get_int(req, "bis") > chat_stand) {
			chat_stand = obs_data_get_int(req, "bis");
		}
	}
	const long long stand = chat_stand;
	pthread_mutex_unlock(&sb_sperre);
	if (an) {
		const char *json = obs_data_get_json(req);
		obs_queue_task(OBS_TASK_UI, chat_ui, bstrdup(json ? json : "{}"), false);
	}
	obs_data_set_bool(res, "an", an);
	obs_data_set_int(res, "stand", stand);
	obs_data_set_string(res, "sprache", TXT("de", "en"));
	/* das Dock kann Emotes zeichnen (`teile` und `bilder`) */
	obs_data_set_bool(res, "emotes", true);
}

static void ws_start(obs_data_t *req, obs_data_t *res, void *p)
{
	UNUSED_PARAMETER(p);
	const bool ok = im_ui(true, obs_data_get_bool(req, "test"), true);
	char fehler[512] = "";
	if (!ok)
		sb_ms_fehler(fehler, sizeof(fehler));
	obs_data_set_bool(res, "ok", ok);
	obs_data_set_string(res, "fehler", fehler);
}

static void ws_stop(obs_data_t *req, obs_data_t *res, void *p)
{
	UNUSED_PARAMETER(req);
	UNUSED_PARAMETER(p);
	obs_data_set_bool(res, "ok", im_ui(false, false, true));
}

void websocket_anmelden(void)
{
	vendor = obs_websocket_register_vendor("streambot");
	if (!vendor) {
		obs_log(LOG_WARNING, "obs-websocket nicht gefunden, Steuerung vom Server nicht möglich");
		return;
	}
	obs_websocket_vendor_register_request(vendor, "einstellen", ws_einstellen, NULL);
	obs_websocket_vendor_register_request(vendor, "status", ws_status, NULL);
	obs_websocket_vendor_register_request(vendor, "start", ws_start, NULL);
	obs_websocket_vendor_register_request(vendor, "stop", ws_stop, NULL);
	obs_websocket_vendor_register_request(vendor, "melden", ws_melden, NULL);
	obs_websocket_vendor_register_request(vendor, "raidFenster", ws_raid_fenster, NULL);
	obs_websocket_vendor_register_request(vendor, "chat", ws_chat, NULL);
}

void websocket_freigeben(void)
{
	pthread_mutex_lock(&sb_sperre);
	bfree(server_json);
	server_json = NULL;
	pthread_mutex_unlock(&sb_sperre);
}

void sb_ms_server(char *puffer, size_t laenge, uint64_t *zeit_ns)
{
	pthread_mutex_lock(&sb_sperre);
	snprintf(puffer, laenge, "%s", server_json ? server_json : "");
	if (zeit_ns)
		*zeit_ns = server_zeit;
	pthread_mutex_unlock(&sb_sperre);
}

bool sb_ms_streaminfo_senden(const char *titel, const char *spiel, const char *tags)
{
	if (!vendor)
		return false;
	obs_data_t *d = obs_data_create();
	obs_data_set_string(d, "art", "streaminfo");
	obs_data_set_string(d, "titel", titel ? titel : "");
	obs_data_set_string(d, "spiel", spiel ? spiel : "");
	obs_data_set_string(d, "tags", tags ? tags : "");
	const bool ok = obs_websocket_vendor_emit_event(vendor, "streaminfo", d);
	obs_data_release(d);
	return ok;
}

bool sb_ms_haken_senden(const char *id, bool haken)
{
	if (!vendor)
		return false;
	obs_data_t *d = obs_data_create();
	obs_data_set_string(d, "art", "startcheck");
	obs_data_set_string(d, "id", id);
	obs_data_set_bool(d, "ok", haken);
	const bool ok = obs_websocket_vendor_emit_event(vendor, "startcheck", d);
	obs_data_release(d);
	return ok;
}

void websocket_chat_neu(void)
{
	pthread_mutex_lock(&sb_sperre);
	chat_stand = 0;
	chat_lauf[0] = 0;
	pthread_mutex_unlock(&sb_sperre);
	if (!vendor)
		return;
	obs_data_t *d = obs_data_create();
	obs_data_set_string(d, "art", "chatReiter");
	obs_websocket_vendor_emit_event(vendor, "chatReiter", d);
	obs_data_release(d);
}

bool sb_ms_chat_senden(const char *ziel, const char *text)
{
	if (!vendor)
		return false;
	obs_data_t *d = obs_data_create();
	obs_data_set_string(d, "art", "chatSenden");
	obs_data_set_string(d, "ziel", ziel ? ziel : "alle");
	obs_data_set_string(d, "text", text ? text : "");
	const bool ok = obs_websocket_vendor_emit_event(vendor, "chatSenden", d);
	obs_data_release(d);
	return ok;
}

bool sb_ms_raid_senden(const char *art, const char *ziel)
{
	if (!vendor)
		return false;
	obs_data_t *d = obs_data_create();
	obs_data_set_string(d, "art", art);
	obs_data_set_string(d, "ziel", ziel ? ziel : "");
	const bool ok = obs_websocket_vendor_emit_event(vendor, art, d);
	obs_data_release(d);
	return ok;
}
