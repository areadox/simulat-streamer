/*
Simulat-Streamer Multistream – Einstellungen laden/speichern und vom Server übernehmen.
Copyright (C) 2026 areadox – GPL-2.0-or-later (siehe plugin-main.c)
*/

#include <stdio.h>
#include <string.h>
#include <util/platform.h>
#include "intern.h"

struct sb_einstellungen cfg = {
	.url = NULL,
	.spuren = 1,
	.abitrate = 160,
	.mit_chat = true,
	.video = {.modus = "obs", .bitrate = 6000, .encoder = "auto"},
};
pthread_mutex_t sb_sperre;
static char letzter_fehler[512] = "";
static char letzter_fehler_en[512] = "";

bool sb_englisch(void)
{
	const char *sprache = obs_get_locale();
	return sprache && *sprache && strncmp(sprache, "de", 2) != 0;
}

void fehler_setzen(const char *deutsch, const char *englisch)
{
	pthread_mutex_lock(&sb_sperre);
	snprintf(letzter_fehler, sizeof(letzter_fehler), "%s", deutsch ? deutsch : "");
	snprintf(letzter_fehler_en, sizeof(letzter_fehler_en), "%s", englisch ? englisch : "");
	pthread_mutex_unlock(&sb_sperre);
	if (deutsch && *deutsch)
		obs_log(LOG_WARNING, "%s", deutsch);
}

void sb_ms_fehler(char *puffer, size_t laenge)
{
	pthread_mutex_lock(&sb_sperre);
	snprintf(puffer, laenge, "%s", letzter_fehler);
	pthread_mutex_unlock(&sb_sperre);
}

void sb_ms_fehler_dock(char *puffer, size_t laenge)
{
	pthread_mutex_lock(&sb_sperre);
	snprintf(puffer, laenge, "%s", TXT(letzter_fehler, letzter_fehler_en));
	pthread_mutex_unlock(&sb_sperre);
}

static char *config_datei(void)
{
	char *ordner = obs_module_config_path("");
	if (ordner) {
		os_mkdirs(ordner);
		bfree(ordner);
	}
	return obs_module_config_path("einstellungen.json");
}

static int begrenzen(long long v, int min, int max)
{
	return v < min ? min : (v > max ? max : (int)v);
}

static void text_kopieren(char *ziel, size_t laenge, const char *quelle)
{
	snprintf(ziel, laenge, "%s", quelle ? quelle : "");
}

static void video_lesen(obs_data_t *v)
{
	if (!v)
		return;
	const char *modus = obs_data_get_string(v, "modus");
	text_kopieren(cfg.video.modus, sizeof(cfg.video.modus), modus && *modus ? modus : "obs");
	text_kopieren(cfg.video.aufloesung, sizeof(cfg.video.aufloesung), obs_data_get_string(v, "aufloesung"));
	cfg.video.fps = begrenzen(obs_data_get_int(v, "fps"), 0, 240);
	cfg.video.bitrate =
		obs_data_has_user_value(v, "bitrate") ? begrenzen(obs_data_get_int(v, "bitrate"), 500, 50000) : 6000;
	const char *enc = obs_data_get_string(v, "encoder");
	text_kopieren(cfg.video.encoder, sizeof(cfg.video.encoder), enc && *enc ? enc : "auto");
}

static obs_data_t *video_schreiben(void)
{
	obs_data_t *v = obs_data_create();
	obs_data_set_string(v, "modus", cfg.video.modus);
	obs_data_set_string(v, "aufloesung", cfg.video.aufloesung);
	obs_data_set_int(v, "fps", cfg.video.fps);
	obs_data_set_int(v, "bitrate", cfg.video.bitrate);
	obs_data_set_string(v, "encoder", cfg.video.encoder);
	return v;
}

void einstellungen_laden(void)
{
	char *pfad = config_datei();
	obs_data_t *d = pfad ? obs_data_create_from_json_file_safe(pfad, "bak") : NULL;
	bfree(pfad);
	if (!d)
		return;
	bfree(cfg.url);
	cfg.url = bstrdup(obs_data_get_string(d, "url"));
	obs_data_set_default_int(d, "spuren", 1);
	obs_data_set_default_int(d, "abitrate", 160);
	cfg.spuren = begrenzen(obs_data_get_int(d, "spuren"), 1, MAX_SPUREN);
	cfg.abitrate = begrenzen(obs_data_get_int(d, "abitrate"), 64, 320);
	cfg.mit_stream = obs_data_get_bool(d, "mitStream");
	cfg.mit_aufnahme = obs_data_get_bool(d, "mitAufnahme");
	obs_data_set_default_bool(d, "mitChat", true);
	cfg.mit_chat = obs_data_get_bool(d, "mitChat");
	obs_data_t *v = obs_data_get_obj(d, "video");
	video_lesen(v);
	obs_data_release(v);
	obs_data_array_release(cfg.hotkey_start);
	obs_data_array_release(cfg.hotkey_stop);
	cfg.hotkey_start = obs_data_get_array(d, "hotkeyStart");
	cfg.hotkey_stop = obs_data_get_array(d, "hotkeyStop");
	obs_data_release(d);
}

void einstellungen_speichern(void)
{
	obs_data_t *d = obs_data_create();
	pthread_mutex_lock(&sb_sperre);
	obs_data_set_string(d, "url", cfg.url ? cfg.url : "");
	pthread_mutex_unlock(&sb_sperre);
	obs_data_set_int(d, "spuren", cfg.spuren);
	obs_data_set_int(d, "abitrate", cfg.abitrate);
	obs_data_set_bool(d, "mitStream", cfg.mit_stream);
	obs_data_set_bool(d, "mitAufnahme", cfg.mit_aufnahme);
	obs_data_set_bool(d, "mitChat", cfg.mit_chat);
	obs_data_t *v = video_schreiben();
	obs_data_set_obj(d, "video", v);
	obs_data_release(v);
	if (sb_hotkeys != OBS_INVALID_HOTKEY_PAIR_ID) {
		obs_data_array_t *a = NULL, *b = NULL;
		obs_hotkey_pair_save(sb_hotkeys, &a, &b);
		obs_data_array_release(cfg.hotkey_start);
		obs_data_array_release(cfg.hotkey_stop);
		cfg.hotkey_start = a;
		cfg.hotkey_stop = b;
	}
	if (cfg.hotkey_start)
		obs_data_set_array(d, "hotkeyStart", cfg.hotkey_start);
	if (cfg.hotkey_stop)
		obs_data_set_array(d, "hotkeyStop", cfg.hotkey_stop);
	char *pfad = config_datei();
	if (pfad)
		obs_data_save_json_safe(d, pfad, "tmp", "bak");
	bfree(pfad);
	obs_data_release(d);
}

/* Vendor-Anfrage „einstellen“ vom Server: {url oder geheim, spuren, abitrate, mitStream, video} */
bool einstellungen_vom_server(obs_data_t *req)
{
	obs_data_t *geheim = obs_data_get_obj(req, "geheim");
	char *entschluesselt = geheim ? schluessel_oeffnen(geheim) : NULL;
	const bool falsch = geheim && !entschluesselt;
	obs_data_release(geheim);
	if (falsch)
		return false;
	const char *url = entschluesselt ? entschluesselt : obs_data_get_string(req, "url");
	if (url && *url) {
		pthread_mutex_lock(&sb_sperre);
		bfree(cfg.url);
		cfg.url = bstrdup(url);
		pthread_mutex_unlock(&sb_sperre);
	}
	bfree(entschluesselt);
	if (obs_data_has_user_value(req, "spuren"))
		cfg.spuren = begrenzen(obs_data_get_int(req, "spuren"), 1, MAX_SPUREN);
	if (obs_data_has_user_value(req, "abitrate"))
		cfg.abitrate = begrenzen(obs_data_get_int(req, "abitrate"), 64, 320);
	if (obs_data_has_user_value(req, "mitStream"))
		cfg.mit_stream = obs_data_get_bool(req, "mitStream");
	obs_data_t *v = obs_data_get_obj(req, "video");
	video_lesen(v);
	obs_data_release(v);
	einstellungen_speichern();
	return true;
}

void einstellungen_freigeben(void)
{
	bfree(cfg.url);
	cfg.url = NULL;
	obs_data_array_release(cfg.hotkey_start);
	obs_data_array_release(cfg.hotkey_stop);
	cfg.hotkey_start = cfg.hotkey_stop = NULL;
}

/* ---------- Für das Dock ---------- */

bool sb_ms_eingestellt(void)
{
	return cfg.url && *cfg.url;
}

int sb_ms_spuren(void)
{
	return cfg.spuren;
}

void sb_ms_url(char *puffer, size_t laenge)
{
	pthread_mutex_lock(&sb_sperre);
	snprintf(puffer, laenge, "%s", cfg.url ? cfg.url : "");
	pthread_mutex_unlock(&sb_sperre);
}

int sb_ms_abitrate(void)
{
	return cfg.abitrate;
}

bool sb_ms_mit_stream(void)
{
	return cfg.mit_stream;
}

bool sb_ms_mit_aufnahme(void)
{
	return cfg.mit_aufnahme;
}

void sb_ms_mit_aufnahme_setzen(bool an)
{
	cfg.mit_aufnahme = an;
	einstellungen_speichern();
}

bool sb_ms_mit_chat(void)
{
	return cfg.mit_chat;
}

void sb_ms_mit_chat_setzen(bool an)
{
	cfg.mit_chat = an;
	einstellungen_speichern();
	websocket_chat_neu();
}

void sb_ms_video_text(char *puffer, size_t laenge)
{
	const struct sb_video *v = &cfg.video;
	if (strcmp(v->modus, "obs") == 0) {
		snprintf(puffer, laenge, "%s",
			 TXT("wie „Stream“ in den OBS-Einstellungen", "like “Stream” in the OBS settings"));
		return;
	}
	const char *enc = strcmp(v->encoder, "x264") == 0 ? TXT("x264 (Prozessor)", "x264 (processor)")
			  : strcmp(v->encoder, "hardware") == 0
				  ? TXT("Grafikkarte", "graphics card")
				  : TXT("Grafikkarte, sonst x264", "graphics card, otherwise x264");
	char fps[16];
	if (v->fps > 0)
		snprintf(fps, sizeof(fps), "%d", v->fps);
	else
		snprintf(fps, sizeof(fps), "OBS-");
	snprintf(puffer, laenge, "%s, %s fps, %d kbit/s, %s%s",
		 v->aufloesung[0] ? v->aufloesung : TXT("OBS-Auflösung", "OBS resolution"), fps, v->bitrate, enc,
		 strcmp(v->modus, "auto") == 0 ? TXT(" (automatisch nach Plattform)", " (automatic by platform)") : "");
}
