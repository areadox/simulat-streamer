/*
Simulat-Streamer Multistream – die SRT-Ausgabe an den Simulat-Streamer:
ein Video-Encoder, eine AAC-Spur pro OBS-Mixer, optional die OBS-Aufnahme mit.
Copyright (C) 2026 areadox – GPL-2.0-or-later (siehe plugin-main.c)
*/

#include <stdio.h>
#include <string.h>
#include <obs-frontend-api.h>
#include <util/platform.h>
#include <util/dstr.h>
#include <util/config-file.h>
#include "intern.h"

static obs_output_t *ausgabe = NULL;
static obs_service_t *dienst = NULL;
static obs_encoder_t *video_enc = NULL;
static obs_encoder_t *audio_enc[MAX_SPUREN] = {0};
static volatile uint64_t start_zeit = 0;
/* Testmodus: der Server leitet nichts an die Plattformen weiter, misst nur */
static volatile bool test_modus = false;
/* Aufnahme wurde vom Plugin gestartet und wird mit ihm gestoppt */
static bool aufnahme_von_uns = false;
/* womit gerade gesendet wird, fürs Dock */
static char video_info[160] = "";

bool ausgabe_aktiv(void)
{
	return ausgabe && obs_output_active(ausgabe);
}

bool ausgabe_test(void)
{
	return ausgabe_aktiv() && test_modus;
}

void ausgabe_freigeben(void)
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

/* ---------- Video-Encoder ---------- */

static bool encoder_vorhanden(const char *id)
{
	const char *t;
	for (size_t i = 0; obs_enum_encoder_types(i, &t); i++)
		if (strcmp(t, id) == 0)
			return true;
	return false;
}

static bool ist_hardware(const char *id)
{
	/* Apple nennt H.264 „avc“, unter Linux heißt VAAPI für H.264 nur so */
	return id && strcmp(id, "obs_x264") != 0 &&
	       (strstr(id, "h264") || strstr(id, ".avc") || strcmp(id, "ffmpeg_vaapi_tex") == 0 ||
		strcmp(id, "ffmpeg_vaapi") == 0);
}

/* H.264 auf der Grafikkarte: AMD, NVIDIA, Intel (in dieser Reihenfolge), unter Linux auch über
 * VAAPI, auf dem Mac über VideoToolbox */
static const char *hardware_encoder(void)
{
	const char *ids[] = {"h264_texture_amf", "obs_nvenc_h264_tex", "jim_nvenc", "obs_qsv11_v2", "obs_qsv11",
			     "ffmpeg_vaapi_tex", "ffmpeg_vaapi", "com.apple.videotoolbox.videoencoder.ave.avc",
			     "com.apple.videotoolbox.videoencoder.h264.gva", NULL};
	for (int i = 0; ids[i]; i++)
		if (encoder_vorhanden(ids[i]))
			return ids[i];
	return NULL;
}

/* `aufloesung` z. B. „1664x936“, leer = wie die Ausgabe von OBS. Vor obs_encoder_set_video aufrufen. */
static void groesse_setzen(obs_encoder_t *e, const char *aufloesung)
{
	struct obs_video_info ovi;
	uint32_t breite = 0, hoehe = 0;
	if (aufloesung && sscanf(aufloesung, "%ux%u", &breite, &hoehe) == 2 && breite && hoehe &&
	    obs_get_video_info(&ovi) && (breite != ovi.output_width || hoehe != ovi.output_height))
		obs_encoder_set_scaled_size(e, breite, hoehe);
}

/* Größe aus „Ausgabe → Erweitert → Streaming → Ausgabe umskalieren“, sonst leer. OBS setzt sie erst
 * beim Start des Streams am Encoder, deshalb steht sie nicht in dessen Einstellungen. */
static const char *groesse_vom_stream(void)
{
	config_t *c = obs_frontend_get_profile_config();
	const char *modus = c ? config_get_string(c, "Output", "Mode") : NULL;
	if (!modus || strcmp(modus, "Advanced") != 0)
		return "";
	/* ab OBS 31 ist es ein Filter (0 = aus), davor ein Häkchen, das danach stehen bleibt */
	const bool an = config_has_user_value(c, "AdvOut", "RescaleFilter")
				? config_get_int(c, "AdvOut", "RescaleFilter") != 0
				: config_get_bool(c, "AdvOut", "Rescale");
	const char *g = an ? config_get_string(c, "AdvOut", "RescaleRes") : NULL;
	return g ? g : "";
}

static obs_encoder_t *encoder_anlegen(const char *id, obs_data_t *s, const char *aufloesung)
{
	obs_encoder_t *e = obs_video_encoder_create(id, "streambot_ms_video", s, NULL);
	if (e) {
		groesse_setzen(e, aufloesung);
		obs_encoder_set_video(e, obs_get_video());
	}
	return e;
}

/* H.264 mit fester Bitrate, wie es alle Plattformen annehmen */
static obs_data_t *h264_werte(const char *id, int bitrate)
{
	obs_data_t *s = obs_encoder_defaults(id);
	if (!s)
		s = obs_data_create();
	obs_data_set_string(s, "rate_control", "CBR");
	obs_data_set_int(s, "bitrate", bitrate);
	obs_data_set_int(s, "keyint_sec", 2);
	if (strcmp(id, "obs_x264") == 0)
		obs_data_set_string(s, "preset", "veryfast");
	return s;
}

/* Der Video-Encoder von OBS „Stream“ (nur Vorlage, Referenz freigeben) */
static obs_encoder_t *stream_encoder(void)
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
	return vorlage;
}

/* Modus „obs“: den Encoder vom Stream mitbenutzen, wenn er läuft (kein zweites Kodieren),
 * sonst einen eigenen mit denselben Einstellungen. Steht dort HEVC oder AV1, entsteht ein eigener
 * mit H.264, denn der Server kopiert das Bild nur, und Twitch und Kick nehmen nichts anderes. */
static obs_encoder_t *encoder_wie_obs(void)
{
	obs_encoder_t *vorlage = stream_encoder();
	const char *aufloesung = groesse_vom_stream();
	if (vorlage) {
		const char *codec = obs_encoder_get_codec(vorlage);
		if (codec && strcmp(codec, "h264") != 0) {
			obs_data_t *alt = obs_encoder_get_settings(vorlage);
			const int bitrate = (int)obs_data_get_int(alt, "bitrate");
			obs_data_release(alt);
			const char *hw = hardware_encoder();
			const char *neu = hw ? hw : "obs_x264";
			obs_data_t *s = h264_werte(neu, bitrate >= 500 ? bitrate : 6000);
			obs_encoder_t *e = encoder_anlegen(neu, s, aufloesung);
			obs_log(LOG_INFO, "Stream in OBS steht auf %s, sende H.264 mit %s", codec, neu);
			snprintf(video_info, sizeof(video_info),
				 TXT("%s, %lld kbit/s (H.264 statt %s)", "%s, %lld kbit/s (H.264 instead of %s)"), neu,
				 obs_data_get_int(s, "bitrate"), codec);
			obs_data_release(s);
			obs_encoder_release(vorlage);
			return e;
		}
		if (obs_encoder_video(vorlage)) {
			snprintf(video_info, sizeof(video_info),
				 TXT("Encoder vom laufenden Stream (%s)", "encoder of the running stream (%s)"),
				 obs_encoder_get_id(vorlage));
			return vorlage;
		}
		obs_data_t *s = obs_encoder_get_settings(vorlage);
		const char *id = obs_encoder_get_id(vorlage);
		obs_encoder_t *e = encoder_anlegen(id, s, aufloesung);
		snprintf(video_info, sizeof(video_info),
			 TXT("%s, %lld kbit/s (wie Stream)", "%s, %lld kbit/s (like the stream)"), id,
			 obs_data_get_int(s, "bitrate"));
		obs_data_release(s);
		obs_encoder_release(vorlage);
		if (e)
			return e;
	}
	return NULL;
}

/* Modus „eigen“/„auto“: Encoder mit den Werten aus dem Tab Multistream */
static obs_encoder_t *encoder_eigene_werte(void)
{
	const struct sb_video *v = &cfg.video;
	const char *id = NULL;
	if (strcmp(v->encoder, "x264") != 0) {
		obs_encoder_t *vorlage = stream_encoder();
		const char *sid = vorlage ? obs_encoder_get_id(vorlage) : NULL;
		id = ist_hardware(sid) && encoder_vorhanden(sid) ? sid : hardware_encoder();
		obs_encoder_release(vorlage);
		if (!id && strcmp(v->encoder, "hardware") == 0)
			obs_log(LOG_WARNING, "kein Hardware-Encoder gefunden, nutze x264");
	}
	if (!id)
		id = "obs_x264";

	obs_data_t *s = h264_werte(id, v->bitrate);
	obs_encoder_t *e = obs_video_encoder_create(id, "streambot_ms_video", s, NULL);
	obs_data_release(s);
	if (!e)
		return NULL;

	struct obs_video_info ovi;
	groesse_setzen(e, v->aufloesung);
	if (v->fps > 0 && obs_get_video_info(&ovi) && ovi.fps_den) {
		const uint32_t basis = ovi.fps_num / ovi.fps_den;
		if (basis > (uint32_t)v->fps && basis % (uint32_t)v->fps == 0)
			obs_encoder_set_frame_rate_divisor(e, basis / (uint32_t)v->fps);
		else if (basis != (uint32_t)v->fps)
			obs_log(LOG_WARNING, "%d fps geht bei %u fps in OBS nicht, sende mit %u fps", v->fps, basis,
				basis);
	}
	obs_encoder_set_video(e, obs_get_video());
	snprintf(video_info, sizeof(video_info), "%s, %s, %d kbit/s", id,
		 v->aufloesung[0] ? v->aufloesung : TXT("OBS-Auflösung", "OBS resolution"), v->bitrate);
	return e;
}

static obs_encoder_t *video_encoder_holen(void)
{
	obs_encoder_t *e = strcmp(cfg.video.modus, "obs") == 0 ? encoder_wie_obs() : encoder_eigene_werte();
	if (e)
		return e;
	obs_log(LOG_INFO, "kein Encoder nach Einstellung möglich, nutze x264 mit 6000 kbit/s");
	obs_data_t *s = h264_werte("obs_x264", 6000);
	e = encoder_anlegen("obs_x264", s, strcmp(cfg.video.modus, "obs") == 0 ? "" : cfg.video.aufloesung);
	obs_data_release(s);
	snprintf(video_info, sizeof(video_info), "obs_x264, 6000 kbit/s (%s)", TXT("Ersatz", "fallback"));
	return e;
}

/* ---------- Starten/Stoppen ---------- */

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
		struct dstr de = {0}, en = {0};
		dstr_printf(&de, "Verbindung zum Simulat-Streamer beendet (Code %lld)%s%s", code, err ? ": " : "",
			    err ? err : "");
		dstr_printf(&en, "Connection to Simulat-Streamer closed (code %lld)%s%s", code, err ? ": " : "",
			    err ? err : "");
		fehler_setzen(de.array, en.array);
		dstr_free(&de);
		dstr_free(&en);
	} else {
		obs_log(LOG_INFO, "Multistream gestoppt");
	}
}

static bool scheitern(const char *deutsch, const char *englisch)
{
	fehler_setzen(deutsch, englisch);
	ausgabe_freigeben();
	return false;
}

bool ausgabe_starten(bool test)
{
	if (ausgabe_aktiv())
		return true;
	test_modus = test;
	if (!sb_ms_eingestellt()) {
		fehler_setzen(
			"Noch keine Server-Adresse. Im Simulat-Streamer-Tab „Multistream“ speichern, während OBS verbunden ist.",
			"No server address yet. Save in the “Multistream” tab of Simulat-Streamer while OBS is connected.");
		return false;
	}
	ausgabe_freigeben();
	fehler_setzen("", "");

	char url[1024];
	sb_ms_url(url, sizeof(url));
	obs_data_t *s = obs_data_create();
	obs_data_set_string(s, "server", url);
	obs_data_set_string(s, "key", "");
	obs_data_set_bool(s, "use_auth", false);
	dienst = obs_service_create_private("rtmp_custom", "streambot_ms_dienst", s);
	obs_data_release(s);

	video_enc = video_encoder_holen();
	const int spuren = cfg.spuren < 1 ? 1 : (cfg.spuren > MAX_SPUREN ? MAX_SPUREN : cfg.spuren);
	for (int i = 0; i < spuren; i++) {
		struct dstr name = {0};
		dstr_printf(&name, "streambot_ms_ton%d", i + 1);
		obs_data_t *as = obs_data_create();
		obs_data_set_int(as, "bitrate", cfg.abitrate);
		audio_enc[i] = obs_audio_encoder_create("ffmpeg_aac", name.array, as, (size_t)i, NULL);
		obs_data_release(as);
		dstr_free(&name);
		if (!audio_enc[i])
			return scheitern("AAC-Encoder konnte nicht erstellt werden",
					 "The AAC encoder could not be created");
		obs_encoder_set_audio(audio_enc[i], obs_get_audio());
	}
	if (!dienst || !video_enc)
		return scheitern("Video-Encoder oder Dienst konnte nicht erstellt werden",
				 "The video encoder or service could not be created");

	ausgabe = obs_output_create("ffmpeg_mpegts_muxer", "streambot_ms_ausgabe", NULL, NULL);
	if (!ausgabe)
		return scheitern("SRT-Ausgabe (ffmpeg_mpegts_muxer) nicht verfügbar",
				 "SRT output (ffmpeg_mpegts_muxer) is not available");
	obs_output_set_service(ausgabe, dienst);
	obs_output_set_video_encoder(ausgabe, video_enc);
	for (int i = 0; i < spuren; i++)
		obs_output_set_audio_encoder(ausgabe, audio_enc[i], (size_t)i);
	obs_output_set_reconnect_settings(ausgabe, 20, 3);
	signal_handler_t *sh = obs_output_get_signal_handler(ausgabe);
	signal_handler_connect(sh, "stop", bei_stopp, NULL);
	signal_handler_connect(sh, "start", bei_start, NULL);

	if (!obs_output_start(ausgabe)) {
		const char *err = obs_output_get_last_error(ausgabe);
		struct dstr de = {0}, en = {0};
		dstr_printf(&de, "Start fehlgeschlagen%s%s",
			    err ? ": " : " (Details im OBS-Log unter Hilfe → Protokolldateien)", err ? err : "");
		dstr_printf(&en, "Start failed%s%s", err ? ": " : " (details in the OBS log under Help → Log Files)",
			    err ? err : "");
		signal_handler_disconnect(sh, "stop", bei_stopp, NULL);
		signal_handler_disconnect(sh, "start", bei_start, NULL);
		scheitern(de.array, en.array);
		dstr_free(&de);
		dstr_free(&en);
		return false;
	}
	obs_log(LOG_INFO, "Multistream %s (%d Tonspuren, %s)", test ? "Test gestartet" : "gestartet", spuren,
		video_info);
	if (!test && cfg.mit_aufnahme && !obs_frontend_recording_active()) {
		obs_frontend_recording_start();
		aufnahme_von_uns = true;
		obs_log(LOG_INFO, "Aufnahme mit dem Multistream gestartet");
	}
	return true;
}

void ausgabe_stoppen(void)
{
	if (ausgabe_aktiv())
		obs_output_stop(ausgabe);
	if (aufnahme_von_uns) {
		aufnahme_von_uns = false;
		if (obs_frontend_recording_active())
			obs_frontend_recording_stop();
	}
}

void aufnahme_vergessen(void)
{
	aufnahme_von_uns = false;
}

/* ---------- Für das Dock ---------- */

bool sb_ms_aktiv(void)
{
	return ausgabe_aktiv();
}

bool sb_ms_verbindet(void)
{
	return ausgabe && obs_output_reconnecting(ausgabe);
}

uint64_t sb_ms_bytes(void)
{
	return ausgabe_aktiv() ? obs_output_get_total_bytes(ausgabe) : 0;
}

uint64_t sb_ms_seit(void)
{
	return ausgabe_aktiv() ? start_zeit : 0;
}

bool sb_ms_test(void)
{
	return ausgabe_test();
}

void sb_ms_gesendet(char *puffer, size_t laenge)
{
	snprintf(puffer, laenge, "%s", ausgabe_aktiv() ? video_info : "");
}
