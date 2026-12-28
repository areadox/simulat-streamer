/* Gemeinsame Teile der C-Dateien des Plugins (nicht für das Dock). */
#pragma once

#include <obs-module.h>
#include <util/threading.h>
#include <plugin-support.h>
#include "streambot.h"

#define MAX_SPUREN 6

/* Bildwerte, die der Server schickt (Tab Multistream → Übertragung) */
struct sb_video {
	char modus[16];      /* obs | eigen | auto */
	char aufloesung[16]; /* "" = wie OBS, sonst z. B. 1920x1080 */
	int fps;             /* 0 = wie OBS */
	int bitrate;         /* kbit/s */
	char encoder[16];    /* auto | hardware | x264 */
};

/* einstellungen.c – gespeichert in <OBS-Konfiguration>/plugin_config/streambot-multistream */
struct sb_einstellungen {
	char *url;
	int spuren;
	int abitrate;
	bool mit_stream;
	bool mit_aufnahme; /* nur im Plugin eingestellt */
	bool mit_chat;     /* nur im Plugin eingestellt */
	struct sb_video video;
	obs_data_array_t *hotkey_start;
	obs_data_array_t *hotkey_stop;
};
extern struct sb_einstellungen cfg;
extern pthread_mutex_t sb_sperre;

void einstellungen_laden(void);
void einstellungen_speichern(void);
/* false, wenn sich die Adresse nicht entschlüsseln ließ; dann bleibt alles, wie es war */
bool einstellungen_vom_server(obs_data_t *req);
void einstellungen_freigeben(void);
void fehler_setzen(const char *deutsch, const char *englisch);

/* ausgabe.c – SRT-Ausgabe, Encoder, Aufnahme */
bool ausgabe_aktiv(void);
bool ausgabe_test(void);
bool ausgabe_starten(bool test);
void ausgabe_stoppen(void);
void ausgabe_freigeben(void);
void aufnahme_vergessen(void);

/* schluessel.cpp – die Adresse mit dem SRT-Passwort geheim empfangen */
void schluessel_nennen(obs_data_t *res);
/* NULL, wenn sie nicht passt; Ergebnis mit bfree freigeben */
char *schluessel_oeffnen(obs_data_t *geheim);

/* websocket.c – Vendor „streambot“ für den Server */
void websocket_anmelden(void);
void websocket_freigeben(void);
/* Chat-Reiter ein-/ausgeschaltet: der Server soll von vorn schicken */
void websocket_chat_neu(void);

/* plugin-main.c – Start/Stopp im UI-Thread von OBS */
bool im_ui(bool start, bool test, bool warten);
extern obs_hotkey_pair_id sb_hotkeys;
