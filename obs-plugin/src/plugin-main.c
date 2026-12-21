/*
Streambot Multistream – OBS-Plugin
Schickt Bild und mehrere Tonspuren über EINE SRT-Verbindung an den Streambot-Server,
der den Stream an Twitch, YouTube, Kick usw. verteilt (pro Ziel eine eigene Tonspur).

Die Einstellungen (Server-Adresse, Anzahl Tonspuren) schickt der Server selbst über
obs-websocket (Vendor „streambot“). In OBS selbst gibt es nur Starten/Stoppen über das
Menü „Werkzeuge“, Hotkeys oder „Zusammen mit Stream starten“.

Copyright (C) 2026 areadox

This program is free software; you can redistribute it and/or modify
it under the terms of the GNU General Public License as published by
the Free Software Foundation; either version 2 of the License, or
(at your option) any later version.

This program is distributed in the hope that it will be useful,
but WITHOUT ANY WARRANTY; without even the implied warranty of
MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
GNU General Public License for more details.

You should have received a copy of the GNU General Public License along
with this program. If not, see <https://www.gnu.org/licenses/>
*/

#include <obs-module.h>
#include <obs-frontend-api.h>
#include <util/platform.h>
#include <util/dstr.h>
#include <util/threading.h>
#include <plugin-support.h>
#include "streambot.h"
#include "obs-websocket-api.h"

OBS_DECLARE_MODULE()

#define MAX_SPUREN 6

/* Einstellungen (gespeichert in <OBS-Konfiguration>/plugin_config/streambot-multistream) */
static char *cfg_url = NULL;
static int cfg_spuren = 1;
static int cfg_abitrate = 160;
static bool cfg_mit_stream = false;
/* nur im Plugin eingestellt (Dock → Einstellungen) */
static bool cfg_mit_aufnahme = false;
/* Aufnahme wurde vom Plugin gestartet und wird mit ihm gestoppt */
static bool aufnahme_von_uns = false;
static obs_data_array_t *cfg_hotkey_start = NULL;
static obs_data_array_t *cfg_hotkey_stop = NULL;

/* Laufzeit */
static obs_output_t *ausgabe = NULL;
static obs_service_t *dienst = NULL;
static obs_encoder_t *video_enc = NULL;
static obs_encoder_t *audio_enc[MAX_SPUREN] = {0};
static obs_hotkey_pair_id hotkeys = OBS_INVALID_HOTKEY_PAIR_ID;
static obs_websocket_vendor vendor = NULL;
static char letzter_fehler[512] = "";
static bool beendet = false;
static volatile uint64_t start_zeit = 0;
/* Testmodus: der Server leitet nichts an die Plattformen weiter, misst nur */
static volatile bool test_modus = false;
/* Zustand der Ziele, den der Server meldet (Vendor-Anfrage „melden“) */
static char *server_json = NULL;
static uint64_t server_zeit = 0;
static pthread_mutex_t sperre;

static void fehler_setzen(const char *text)
{
	pthread_mutex_lock(&sperre);
	snprintf(letzter_fehler, sizeof(letzter_fehler), "%s", text ? text : "");
	pthread_mutex_unlock(&sperre);
	if (text && *text)
		obs_log(LOG_WARNING, "%s", text);
}

/* ---------- Einstellungen laden/speichern ---------- */

static char *config_datei(void)
{
	char *ordner = obs_module_config_path("");
	if (ordner) {
		os_mkdirs(ordner);
		bfree(ordner);
	}
	return obs_module_config_path("einstellungen.json");
}

static void einstellungen_laden(void)
{
	char *pfad = config_datei();
	obs_data_t *d = pfad ? obs_data_create_from_json_file_safe(pfad, "bak") : NULL;
	bfree(pfad);
	if (!d)
		return;
	bfree(cfg_url);
	cfg_url = bstrdup(obs_data_get_string(d, "url"));
	obs_data_set_default_int(d, "spuren", 1);
	obs_data_set_default_int(d, "abitrate", 160);
	cfg_spuren = (int)obs_data_get_int(d, "spuren");
	cfg_abitrate = (int)obs_data_get_int(d, "abitrate");
	cfg_mit_stream = obs_data_get_bool(d, "mitStream");
	cfg_mit_aufnahme = obs_data_get_bool(d, "mitAufnahme");
	obs_data_array_release(cfg_hotkey_start);
	obs_data_array_release(cfg_hotkey_stop);
	cfg_hotkey_start = obs_data_get_array(d, "hotkeyStart");
	cfg_hotkey_stop = obs_data_get_array(d, "hotkeyStop");
	obs_data_release(d);
}

static void einstellungen_speichern(void)
{
	obs_data_t *d = obs_data_create();
	obs_data_set_string(d, "url", cfg_url ? cfg_url : "");
	obs_data_set_int(d, "spuren", cfg_spuren);
	obs_data_set_int(d, "abitrate", cfg_abitrate);
	obs_data_set_bool(d, "mitStream", cfg_mit_stream);
	obs_data_set_bool(d, "mitAufnahme", cfg_mit_aufnahme);
	if (hotkeys != OBS_INVALID_HOTKEY_PAIR_ID) {
		obs_data_array_t *a = NULL, *b = NULL;
		obs_hotkey_pair_save(hotkeys, &a, &b);
		obs_data_array_release(cfg_hotkey_start);
		obs_data_array_release(cfg_hotkey_stop);
		cfg_hotkey_start = a;
		cfg_hotkey_stop = b;
	}
	if (cfg_hotkey_start)
		obs_data_set_array(d, "hotkeyStart", cfg_hotkey_start);
	if (cfg_hotkey_stop)
		obs_data_set_array(d, "hotkeyStop", cfg_hotkey_stop);
	char *pfad = config_datei();
	if (pfad)
		obs_data_save_json_safe(d, pfad, "tmp", "bak");
	bfree(pfad);
	obs_data_release(d);
}

/* ---------- Ausgabe ---------- */

static bool aktiv(void)
{
	return ausgabe && obs_output_active(ausgabe);
}

static void aufraeumen(void)
{
	if (ausgabe) {
		if (obs_output_active(ausgabe))
			obs_output_force_stop(ausgabe);
		obs_output_release(ausgabe);
		ausgabe = NULL;
	}
	obs_service_release(dienst);
	dienst = NULL;
	obs_encoder_release(video_enc);
	video_enc = NULL;
	for (int i = 0; i < MAX_SPUREN; i++) {
		obs_encoder_release(audio_enc[i]);
		audio_enc[i] = NULL;
	}
}

/* Den Video-Encoder von OBS „Stream“ mitbenutzen, wenn er schon läuft (kein zweites Kodieren).
 * Ist er noch nicht eingerichtet (Stream aus), einen eigenen mit denselben Einstellungen anlegen. */
static obs_encoder_t *eigener_encoder(const char *id, obs_data_t *s)
{
	obs_encoder_t *e = obs_video_encoder_create(id, "streambot_ms_video", s, NULL);
	if (e)
		obs_encoder_set_video(e, obs_get_video());
	return e;
}

static obs_encoder_t *video_encoder_holen(void)
{
	obs_encoder_t *vorlage = NULL;
	obs_output_t *so = obs_frontend_get_streaming_output();
	if (so) {
		obs_encoder_t *e = obs_output_get_video_encoder(so);
		vorlage = e ? obs_encoder_get_ref(e) : NULL;
		obs_output_release(so);
	}
	const char *namen[] = {"advanced_video_stream", "simple_video_stream", NULL};
	for (int i = 0; !vorlage && namen[i]; i++)
		vorlage = obs_get_encoder_by_name(namen[i]);

	if (vorlage) {
		if (obs_encoder_video(vorlage))
			return vorlage;
		obs_data_t *s = obs_encoder_get_settings(vorlage);
		obs_encoder_t *e = eigener_encoder(obs_encoder_get_id(vorlage), s);
		obs_log(LOG_INFO, "Stream-Encoder %s noch nicht aktiv, nutze eigenen mit gleichen Einstellungen",
			obs_encoder_get_id(vorlage));
		obs_data_release(s);
		obs_encoder_release(vorlage);
		if (e)
			return e;
	}
	obs_log(LOG_INFO, "kein Stream-Encoder von OBS nutzbar, nutze x264 mit 6000 Kbps");
	obs_data_t *s = obs_data_create();
	obs_data_set_string(s, "rate_control", "CBR");
	obs_data_set_int(s, "bitrate", 6000);
	obs_data_set_int(s, "keyint_sec", 2);
	obs_data_set_string(s, "preset", "veryfast");
	obs_encoder_t *e = eigener_encoder("obs_x264", s);
	obs_data_release(s);
	return e;
}

static void bei_start(void *data, calldata_t *cd)
{
	UNUSED_PARAMETER(data);
	UNUSED_PARAMETER(cd);
	start_zeit = os_gettime_ns();
}

static void bei_stopp(void *data, calldata_t *cd)
{
	UNUSED_PARAMETER(data);
	start_zeit = 0;
	long long code = calldata_int(cd, "code");
	if (code != OBS_OUTPUT_SUCCESS) {
		const char *err = ausgabe ? obs_output_get_last_error(ausgabe) : NULL;
		struct dstr t = {0};
		dstr_printf(&t, "Verbindung zum Streambot-Server beendet (Code %lld)%s%s", code, err ? ": " : "",
			    err ? err : "");
		fehler_setzen(t.array);
		dstr_free(&t);
	} else {
		obs_log(LOG_INFO, "Multistream gestoppt");
	}
}

static bool starten(bool test)
{
	if (aktiv())
		return true;
	test_modus = test;
	if (!cfg_url || !*cfg_url) {
		fehler_setzen(
			"Noch keine Server-Adresse. Im Streambot-Tab „Multistream“ speichern, während OBS verbunden ist.");
		return false;
	}
	aufraeumen();
	fehler_setzen("");

	obs_data_t *s = obs_data_create();
	obs_data_set_string(s, "server", cfg_url);
	obs_data_set_string(s, "key", "");
	obs_data_set_bool(s, "use_auth", false);
	dienst = obs_service_create_private("rtmp_custom", "streambot_ms_dienst", s);
	obs_data_release(s);

	video_enc = video_encoder_holen();
	int spuren = cfg_spuren < 1 ? 1 : (cfg_spuren > MAX_SPUREN ? MAX_SPUREN : cfg_spuren);
	for (int i = 0; i < spuren; i++) {
		struct dstr name = {0};
		dstr_printf(&name, "streambot_ms_ton%d", i + 1);
		obs_data_t *as = obs_data_create();
		obs_data_set_int(as, "bitrate", cfg_abitrate);
		audio_enc[i] = obs_audio_encoder_create("ffmpeg_aac", name.array, as, (size_t)i, NULL);
		obs_data_release(as);
		dstr_free(&name);
		if (!audio_enc[i]) {
			fehler_setzen("AAC-Encoder konnte nicht erstellt werden");
			aufraeumen();
			return false;
		}
		obs_encoder_set_audio(audio_enc[i], obs_get_audio());
	}
	if (!dienst || !video_enc) {
		fehler_setzen("Video-Encoder oder Dienst konnte nicht erstellt werden");
		aufraeumen();
		return false;
	}

	ausgabe = obs_output_create("ffmpeg_mpegts_muxer", "streambot_ms_ausgabe", NULL, NULL);
	if (!ausgabe) {
		fehler_setzen("SRT-Ausgabe (ffmpeg_mpegts_muxer) nicht verfügbar");
		aufraeumen();
		return false;
	}
	obs_output_set_service(ausgabe, dienst);
	obs_output_set_video_encoder(ausgabe, video_enc);
	for (int i = 0; i < spuren; i++)
		obs_output_set_audio_encoder(ausgabe, audio_enc[i], (size_t)i);
	obs_output_set_reconnect_settings(ausgabe, 20, 3);
	signal_handler_connect(obs_output_get_signal_handler(ausgabe), "stop", bei_stopp, NULL);
	signal_handler_connect(obs_output_get_signal_handler(ausgabe), "start", bei_start, NULL);

	if (!obs_output_start(ausgabe)) {
		const char *err = obs_output_get_last_error(ausgabe);
		struct dstr t = {0};
		dstr_printf(&t, "Start fehlgeschlagen%s%s",
			    err ? ": " : " (Details im OBS-Log unter Hilfe → Protokolldateien)", err ? err : "");
		fehler_setzen(t.array);
		dstr_free(&t);
		signal_handler_disconnect(obs_output_get_signal_handler(ausgabe), "stop", bei_stopp, NULL);
		signal_handler_disconnect(obs_output_get_signal_handler(ausgabe), "start", bei_start, NULL);
		aufraeumen();
		return false;
	}
	obs_log(LOG_INFO, "Multistream %s (%d Tonspuren)", test ? "Test gestartet" : "gestartet", spuren);
	if (!test && cfg_mit_aufnahme && !obs_frontend_recording_active()) {
		obs_frontend_recording_start();
		aufnahme_von_uns = true;
		obs_log(LOG_INFO, "Aufnahme mit dem Multistream gestartet");
	}
	return true;
}

static void stoppen(void)
{
	if (aktiv())
		obs_output_stop(ausgabe);
	if (aufnahme_von_uns) {
		aufnahme_von_uns = false;
		if (obs_frontend_recording_active())
			obs_frontend_recording_stop();
	}
}

/* ---------- Für das Dock ---------- */

bool sb_ms_aktiv(void)
{
	return aktiv();
}

bool sb_ms_verbindet(void)
{
	return ausgabe && obs_output_reconnecting(ausgabe);
}

bool sb_ms_eingestellt(void)
{
	return cfg_url && *cfg_url;
}

int sb_ms_spuren(void)
{
	return cfg_spuren;
}

uint64_t sb_ms_bytes(void)
{
	return aktiv() ? obs_output_get_total_bytes(ausgabe) : 0;
}

uint64_t sb_ms_seit(void)
{
	return aktiv() ? start_zeit : 0;
}

void sb_ms_fehler(char *puffer, size_t laenge)
{
	pthread_mutex_lock(&sperre);
	snprintf(puffer, laenge, "%s", letzter_fehler);
	pthread_mutex_unlock(&sperre);
}

void sb_ms_url(char *puffer, size_t laenge)
{
	pthread_mutex_lock(&sperre);
	snprintf(puffer, laenge, "%s", cfg_url ? cfg_url : "");
	pthread_mutex_unlock(&sperre);
}

int sb_ms_abitrate(void)
{
	return cfg_abitrate;
}

bool sb_ms_mit_stream(void)
{
	return cfg_mit_stream;
}

bool sb_ms_mit_aufnahme(void)
{
	return cfg_mit_aufnahme;
}

void sb_ms_mit_aufnahme_setzen(bool an)
{
	cfg_mit_aufnahme = an;
	einstellungen_speichern();
}

void sb_ms_server(char *puffer, size_t laenge, uint64_t *zeit_ns)
{
	pthread_mutex_lock(&sperre);
	snprintf(puffer, laenge, "%s", server_json ? server_json : "");
	if (zeit_ns)
		*zeit_ns = server_zeit;
	pthread_mutex_unlock(&sperre);
}

bool sb_ms_starten(bool test)
{
	return starten(test);
}

bool sb_ms_test(void)
{
	return aktiv() && test_modus;
}

void sb_ms_stoppen(void)
{
	stoppen();
}

/* Start/Stopp immer im UI-Thread von OBS ausführen */
struct auftrag {
	bool start;
	bool test;
	bool ok;
};

static void auftrag_ausfuehren(void *p)
{
	struct auftrag *a = p;
	if (a->start) {
		a->ok = starten(a->test);
	} else {
		stoppen();
		a->ok = true;
	}
}

static bool im_ui(bool start, bool test, bool warten)
{
	if (beendet)
		return false;
	if (obs_in_task_thread(OBS_TASK_UI)) {
		struct auftrag a = {start, test, false};
		auftrag_ausfuehren(&a);
		return a.ok;
	}
	if (warten) {
		struct auftrag a = {start, test, false};
		obs_queue_task(OBS_TASK_UI, auftrag_ausfuehren, &a, true);
		return a.ok;
	}
	static struct auftrag an = {true, false, false}, aus = {false, false, false};
	obs_queue_task(OBS_TASK_UI, auftrag_ausfuehren, start ? &an : &aus, false);
	return true;
}

/* ---------- Menü, Hotkeys, OBS-Ereignisse ---------- */

static void menue_umschalten(void *data)
{
	UNUSED_PARAMETER(data);
	if (aktiv())
		stoppen();
	else
		starten(false);
}

static bool hotkey_start(void *data, obs_hotkey_pair_id id, obs_hotkey_t *hk, bool pressed)
{
	UNUSED_PARAMETER(data);
	UNUSED_PARAMETER(id);
	UNUSED_PARAMETER(hk);
	if (!pressed || aktiv())
		return false;
	return im_ui(true, false, false);
}

static bool hotkey_stop(void *data, obs_hotkey_pair_id id, obs_hotkey_t *hk, bool pressed)
{
	UNUSED_PARAMETER(data);
	UNUSED_PARAMETER(id);
	UNUSED_PARAMETER(hk);
	if (!pressed || !aktiv())
		return false;
	return im_ui(false, false, false);
}

static void bei_ereignis(enum obs_frontend_event e, void *data)
{
	UNUSED_PARAMETER(data);
	switch (e) {
	case OBS_FRONTEND_EVENT_STREAMING_STARTED:
		if (cfg_mit_stream)
			starten(false);
		break;
	case OBS_FRONTEND_EVENT_STREAMING_STOPPING:
		if (cfg_mit_stream)
			stoppen();
		break;
	case OBS_FRONTEND_EVENT_RECORDING_STOPPED:
		aufnahme_von_uns = false;
		break;
	case OBS_FRONTEND_EVENT_EXIT:
		einstellungen_speichern();
		beendet = true;
		aufraeumen();
		break;
	default:
		break;
	}
}

/* ---------- obs-websocket: Vendor „streambot“ ---------- */

static void ws_einstellen(obs_data_t *req, obs_data_t *res, void *p)
{
	UNUSED_PARAMETER(p);
	const char *url = obs_data_get_string(req, "url");
	if (url && *url) {
		pthread_mutex_lock(&sperre);
		bfree(cfg_url);
		cfg_url = bstrdup(url);
		pthread_mutex_unlock(&sperre);
	}
	if (obs_data_has_user_value(req, "spuren")) {
		int n = (int)obs_data_get_int(req, "spuren");
		cfg_spuren = n < 1 ? 1 : (n > MAX_SPUREN ? MAX_SPUREN : n);
	}
	if (obs_data_has_user_value(req, "abitrate")) {
		int b = (int)obs_data_get_int(req, "abitrate");
		cfg_abitrate = b < 64 ? 64 : (b > 320 ? 320 : b);
	}
	if (obs_data_has_user_value(req, "mitStream"))
		cfg_mit_stream = obs_data_get_bool(req, "mitStream");
	einstellungen_speichern();
	obs_data_set_bool(res, "ok", true);
}

static void ws_status(obs_data_t *req, obs_data_t *res, void *p)
{
	UNUSED_PARAMETER(req);
	UNUSED_PARAMETER(p);
	obs_data_set_string(res, "version", PLUGIN_VERSION);
	obs_data_set_bool(res, "aktiv", aktiv());
	obs_data_set_bool(res, "verbindet", ausgabe && obs_output_reconnecting(ausgabe));
	obs_data_set_bool(res, "urlGesetzt", cfg_url && *cfg_url);
	obs_data_set_int(res, "spuren", cfg_spuren);
	obs_data_set_bool(res, "mitStream", cfg_mit_stream);
	obs_data_set_string(res, "fehler", letzter_fehler);
	obs_data_set_bool(res, "test", aktiv() && test_modus);
}

static void ws_melden(obs_data_t *req, obs_data_t *res, void *p)
{
	UNUSED_PARAMETER(p);
	const char *json = obs_data_get_json(req);
	pthread_mutex_lock(&sperre);
	bfree(server_json);
	server_json = bstrdup(json ? json : "");
	server_zeit = os_gettime_ns();
	pthread_mutex_unlock(&sperre);
	obs_data_set_bool(res, "ok", true);
}

static void ws_start(obs_data_t *req, obs_data_t *res, void *p)
{
	UNUSED_PARAMETER(p);
	bool ok = im_ui(true, obs_data_get_bool(req, "test"), true);
	obs_data_set_bool(res, "ok", ok);
	obs_data_set_string(res, "fehler", ok ? "" : letzter_fehler);
}

static void ws_stop(obs_data_t *req, obs_data_t *res, void *p)
{
	UNUSED_PARAMETER(req);
	UNUSED_PARAMETER(p);
	obs_data_set_bool(res, "ok", im_ui(false, false, true));
}

/* ---------- Modul ---------- */

bool obs_module_load(void)
{
	pthread_mutex_init(&sperre, NULL);
	einstellungen_laden();
	obs_frontend_add_event_callback(bei_ereignis, NULL);
	obs_frontend_add_tools_menu_item("Streambot Multistream starten/stoppen", menue_umschalten, NULL);
	hotkeys = obs_hotkey_pair_register_frontend("streambot_ms_start", "Streambot Multistream starten",
						    "streambot_ms_stop", "Streambot Multistream stoppen", hotkey_start,
						    hotkey_stop, NULL, NULL);
	if (cfg_hotkey_start || cfg_hotkey_stop)
		obs_hotkey_pair_load(hotkeys, cfg_hotkey_start, cfg_hotkey_stop);
	sb_dock_anlegen();
	obs_log(LOG_INFO, "Streambot Multistream geladen (Version %s)", PLUGIN_VERSION);
	return true;
}

void obs_module_post_load(void)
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
}

void obs_module_unload(void)
{
	obs_frontend_remove_event_callback(bei_ereignis, NULL);
	if (hotkeys != OBS_INVALID_HOTKEY_PAIR_ID)
		obs_hotkey_pair_unregister(hotkeys);
	aufraeumen();
	bfree(cfg_url);
	cfg_url = NULL;
	obs_data_array_release(cfg_hotkey_start);
	obs_data_array_release(cfg_hotkey_stop);
	cfg_hotkey_start = cfg_hotkey_stop = NULL;
	bfree(server_json);
	server_json = NULL;
	pthread_mutex_destroy(&sperre);
}

const char *obs_module_name(void)
{
	return "Streambot Multistream";
}

const char *obs_module_description(void)
{
	return "Schickt Bild und mehrere Tonspuren per SRT an den Streambot-Server.";
}
