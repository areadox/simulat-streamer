/*
Simulat-Streamer Multistream – OBS-Plugin
Schickt Bild und mehrere Tonspuren über EINE SRT-Verbindung an den Simulat-Streamer,
der den Stream an Twitch, YouTube, Kick usw. verteilt (pro Ziel eine eigene Tonspur).

Aufbau:
  plugin-main.c   Modul, Menü „Werkzeuge“, Hotkeys, OBS-Ereignisse
  einstellungen.c Einstellungen laden/speichern, Werte vom Server übernehmen
  ausgabe.c       SRT-Ausgabe, Video-/Audio-Encoder, Aufnahme
  websocket.c     obs-websocket-Vendor „streambot“ (Server stellt ein, startet, meldet)
  dock.cpp        Dock in OBS (Reiter Info und Einstellungen)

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

#include <obs-frontend-api.h>
#include "intern.h"

OBS_DECLARE_MODULE()

obs_hotkey_pair_id sb_hotkeys = OBS_INVALID_HOTKEY_PAIR_ID;
static bool beendet = false;

/* ---------- Start/Stopp immer im UI-Thread von OBS ---------- */

struct auftrag {
	bool start;
	bool test;
	bool ok;
};

static void auftrag_ausfuehren(void *p)
{
	struct auftrag *a = p;
	if (a->start) {
		a->ok = ausgabe_starten(a->test);
	} else {
		ausgabe_stoppen();
		a->ok = true;
	}
}

bool im_ui(bool start, bool test, bool warten)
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

/* Fürs Dock (läuft schon im UI-Thread) */
bool sb_ms_starten(bool test)
{
	return ausgabe_starten(test);
}

void sb_ms_stoppen(void)
{
	ausgabe_stoppen();
}

/* ---------- Menü, Hotkeys, OBS-Ereignisse ---------- */

static void menue_umschalten(void *data)
{
	UNUSED_PARAMETER(data);
	if (ausgabe_aktiv())
		ausgabe_stoppen();
	else
		ausgabe_starten(false);
}

static bool hotkey_start(void *data, obs_hotkey_pair_id id, obs_hotkey_t *hk, bool pressed)
{
	UNUSED_PARAMETER(data);
	UNUSED_PARAMETER(id);
	UNUSED_PARAMETER(hk);
	if (!pressed || ausgabe_aktiv())
		return false;
	return im_ui(true, false, false);
}

static bool hotkey_stop(void *data, obs_hotkey_pair_id id, obs_hotkey_t *hk, bool pressed)
{
	UNUSED_PARAMETER(data);
	UNUSED_PARAMETER(id);
	UNUSED_PARAMETER(hk);
	if (!pressed || !ausgabe_aktiv())
		return false;
	return im_ui(false, false, false);
}

static void bei_ereignis(enum obs_frontend_event e, void *data)
{
	UNUSED_PARAMETER(data);
	switch (e) {
	case OBS_FRONTEND_EVENT_STREAMING_STARTED:
		if (cfg.mit_stream)
			ausgabe_starten(false);
		break;
	case OBS_FRONTEND_EVENT_STREAMING_STOPPING:
		if (cfg.mit_stream)
			ausgabe_stoppen();
		break;
	case OBS_FRONTEND_EVENT_RECORDING_STOPPED:
		aufnahme_vergessen();
		break;
	case OBS_FRONTEND_EVENT_EXIT:
		einstellungen_speichern();
		beendet = true;
		ausgabe_freigeben();
		break;
	default:
		break;
	}
}

/* ---------- Modul ---------- */

bool obs_module_load(void)
{
	pthread_mutex_init(&sb_sperre, NULL);
	einstellungen_laden();
	obs_frontend_add_event_callback(bei_ereignis, NULL);
	obs_frontend_add_tools_menu_item(TXT("Simulat-Streamer Multistream starten/stoppen",
					     "Simulat-Streamer multistream start/stop"),
					 menue_umschalten, NULL);
	sb_hotkeys = obs_hotkey_pair_register_frontend(
		"streambot_ms_start", TXT("Simulat-Streamer Multistream starten", "Start Simulat-Streamer multistream"),
		"streambot_ms_stop", TXT("Simulat-Streamer Multistream stoppen", "Stop Simulat-Streamer multistream"),
		hotkey_start, hotkey_stop, NULL, NULL);
	if (cfg.hotkey_start || cfg.hotkey_stop)
		obs_hotkey_pair_load(sb_hotkeys, cfg.hotkey_start, cfg.hotkey_stop);
	sb_dock_anlegen();
	obs_log(LOG_INFO, "Simulat-Streamer Multistream geladen (Version %s)", PLUGIN_VERSION);
	return true;
}

void obs_module_post_load(void)
{
	websocket_anmelden();
}

void obs_module_unload(void)
{
	obs_frontend_remove_event_callback(bei_ereignis, NULL);
	if (sb_hotkeys != OBS_INVALID_HOTKEY_PAIR_ID)
		obs_hotkey_pair_unregister(sb_hotkeys);
	ausgabe_freigeben();
	einstellungen_freigeben();
	websocket_freigeben();
	pthread_mutex_destroy(&sb_sperre);
}

const char *obs_module_name(void)
{
	return "Simulat-Streamer Multistream";
}

const char *obs_module_description(void)
{
	return TXT("Schickt Bild und mehrere Tonspuren per SRT an den Simulat-Streamer.",
		   "Sends video and several audio tracks to Simulat-Streamer via SRT.");
}
