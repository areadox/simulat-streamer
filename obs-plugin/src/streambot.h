/* Schnittstelle zwischen Plugin (plugin-main.c) und Dock (dock.cpp). */
#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Texte in der Sprache von OBS: Deutsch auf Deutsch, sonst Englisch */
bool sb_englisch(void);
#define TXT(deutsch, englisch) (sb_englisch() ? (englisch) : (deutsch))

bool sb_ms_aktiv(void);
bool sb_ms_verbindet(void);
bool sb_ms_eingestellt(void);
int sb_ms_spuren(void);
/* Vom Server eingestellt: SRT-Adresse, Audio-Bitrate (kbps), mit „Stream starten“ zusammen */
void sb_ms_url(char *puffer, size_t laenge);
int sb_ms_abitrate(void);
bool sb_ms_mit_stream(void);
/* Beim Multistream-Start (nicht im Test) auch die OBS-Aufnahme starten/stoppen */
bool sb_ms_mit_aufnahme(void);
void sb_ms_mit_aufnahme_setzen(bool an);
/* Chat-Reiter im Dock; ausgeschaltet schickt der Server keinen Chat */
bool sb_ms_mit_chat(void);
void sb_ms_mit_chat_setzen(bool an);
uint64_t sb_ms_bytes(void);
/* Zeitpunkt des Starts (os_gettime_ns), 0 = läuft nicht */
uint64_t sb_ms_seit(void);
/* Letzter Fehler: für den Server immer deutsch (er übersetzt selbst), für das Dock in der Sprache von OBS */
void sb_ms_fehler(char *puffer, size_t laenge);
void sb_ms_fehler_dock(char *puffer, size_t laenge);
/* Bildwerte laut Server als Text, und womit gerade wirklich gesendet wird ("" wenn aus) */
void sb_ms_video_text(char *puffer, size_t laenge);
void sb_ms_gesendet(char *puffer, size_t laenge);
/* Letzte Meldung des Servers als JSON ({eingang, tonspuren, ziele:[{name, tonspur, zustand, fehler}]}) und ihr Alter */
void sb_ms_server(char *puffer, size_t laenge, uint64_t *zeit_ns);
/* Starten/Stoppen, nur im UI-Thread aufrufen */
bool sb_ms_starten(bool test);
/* Titel/Spiel/Tags an den Server schicken (Vendor-Event „streaminfo“), false ohne obs-websocket */
bool sb_ms_streaminfo_senden(const char *titel, const char *spiel, const char *tags);
bool sb_ms_test(void);
void sb_ms_stoppen(void);

/* Raid: art = "raid" (mit ziel), "keinRaid" oder "raidAbbrechen" an den Server */
bool sb_ms_raid_senden(const char *art, const char *ziel);
/* Raid-Fenster öffnen (UI-Thread), json = {vorschlaege:[{login,name,spiel,zuschauer,titel}], hinweis, kanal} */
void sb_raid_fenster_zeigen(const char *json);

/* Checkliste vor dem Livegehen: Punkt abhaken (Vendor-Event „startcheck“) */
bool sb_ms_haken_senden(const char *id, bool ok);
/* Startet; ist in der Checkliste noch etwas offen, erst das Fenster dazu zeigen (UI-Thread) */
void sb_dock_starten(void);

/* Chat: ziel = "alle", "twitch", "youtube" oder "kick" */
bool sb_ms_chat_senden(const char *ziel, const char *text);
/* Neues für den Chat-Reiter (UI-Thread), json = {neu, ab, kanaele:[{id,liest,schreibt}], liste:[{n,art,…}]} */
void sb_dock_chat(const char *json);

void sb_dock_anlegen(void);

#ifdef __cplusplus
}
#endif
