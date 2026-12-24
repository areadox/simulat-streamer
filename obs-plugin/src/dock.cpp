/*
Simulat-Streamer Multistream – Dock in OBS: Live-Zeit, Bitrate, Tonspuren, Zustand der Ziele
(meldet der Simulat-Streamer) und ein Start/Stopp-Knopf.

Copyright (C) 2026 areadox – GPL-2.0-or-later (siehe plugin-main.c)
*/

#include <obs-module.h>
#include <obs-frontend-api.h>
#include <util/platform.h>
#include <util/config-file.h>

#include <algorithm>
#include <vector>

#include <QCheckBox>
#include <QDialog>
#include <QHBoxLayout>
#include <QListWidget>
#include <QPointer>
#include <QFrame>
#include <QGridLayout>
#include <QFormLayout>
#include <QLabel>
#include <QLineEdit>
#include <QMessageBox>
#include <QPushButton>
#include <QScrollArea>
#include <QTabWidget>
#include <QString>
#include <QStringList>
#include <QTimer>
#include <QVBoxLayout>
#include <QWidget>

#include "streambot.h"

namespace {

struct Dock {
	QWidget *w = nullptr;
	QLabel *kopf = nullptr;
	QLabel *info = nullptr;
	/* Titel, Spiel, Tags: werden vom Server übernommen, solange man nicht selbst tippt */
	QLineEdit *titel = nullptr;
	QLineEdit *spiel = nullptr;
	QLineEdit *tags = nullptr;
	QPushButton *infoKnopf = nullptr;
	QLabel *infoErgebnis = nullptr;
	bool info_bearbeitet = false;
	uint64_t info_gesendet = 0;
	QPushButton *knopf = nullptr;
	QPushButton *testKnopf = nullptr;
	QLabel *test = nullptr;
	QLabel *ziele = nullptr;
	/* Stream-Ende mit dem Abspann (Raid, Beenden) */
	QLabel *ende = nullptr;
	QPushButton *raidAbbrechen = nullptr;
	QLabel *fehler = nullptr;
	/* Häkchen-Tabelle: Quellen × Tonspuren */
	QWidget *verteilung = nullptr;
	QGridLayout *raster = nullptr;
	QString raster_kennung;
	std::vector<std::vector<QCheckBox *>> haken;
	std::vector<QString> haken_quellen;
	std::vector<QLabel *> ziel_labels;
	QLabel *verbindung = nullptr;
	uint64_t letzte_bytes = 0;
	uint64_t letzte_zeit = 0;
	double kbps = 0.0;
};

QString dauer(uint64_t seit)
{
	if (!seit)
		return QString();
	uint64_t s = (os_gettime_ns() - seit) / 1000000000ULL;
	const uint64_t h = s / 3600;
	s %= 3600;
	const uint64_t m = s / 60;
	s %= 60;
	if (h)
		return QString("%1:%2:%3").arg(h).arg(m, 2, 10, QChar('0')).arg(s, 2, 10, QChar('0'));
	return QString("%1:%2").arg(m).arg(s, 2, 10, QChar('0'));
}

QString farbe(const char *zustand)
{
	const QString z = QString::fromUtf8(zustand ? zustand : "");
	if (z == "live")
		return "#2ecc71";
	if (z == "verbindet")
		return "#f1c40f";
	if (z == "fehler")
		return "#ff5c5c";
	return "#8d93a5";
}

QString zustand_text(const char *zustand)
{
	const QString z = QString::fromUtf8(zustand ? zustand : "");
	if (z == "live")
		return "live";
	if (z == "verbindet")
		return TXT("verbindet …", "connecting …");
	if (z == "fehler")
		return TXT("Fehler", "error");
	if (z == "aus")
		return TXT("aus", "off");
	return TXT("bereit", "ready");
}

/* Letzte Meldung des Servers (nullptr, wenn keine oder älter als 10 s); obs_data_release nicht vergessen */
obs_data_t *server_meldung()
{
	static char puffer[32768];
	uint64_t zeit = 0;
	sb_ms_server(puffer, sizeof(puffer), &zeit);
	if (!zeit || os_gettime_ns() - zeit > 10000000000ULL || !puffer[0])
		return nullptr;
	return obs_data_create_from_json(puffer);
}

QString ziele_html(obs_data_t *d)
{
	if (!d)
		return TXT(
			"<span style='color:#8d93a5'>Keine Meldung vom Simulat-Streamer. Ist OBS dort verbunden "
			"(Übersicht → OBS) und Multistream eingeschaltet?</span>",
			"<span style='color:#8d93a5'>No report from Simulat-Streamer. Is OBS connected there (Overview → OBS) and multistream switched on?</span>");
	QString html;
	obs_data_array_t *liste = obs_data_get_array(d, "ziele");
	const size_t n = liste ? obs_data_array_count(liste) : 0;
	for (size_t i = 0; i < n; i++) {
		obs_data_t *z = obs_data_array_item(liste, i);
		const char *zst = obs_data_get_string(z, "zustand");
		const QString name = QString::fromUtf8(obs_data_get_string(z, "name")).toHtmlEscaped();
		const long long spur = obs_data_get_int(z, "tonspur");
		const long long vod = obs_data_get_int(z, "vodspur");
		const bool test = QString::fromUtf8(zst) == "test";
		html += QString(TXT("<div><b>%1</b> <span style='color:#8d93a5'>Spur %2%3</span> &nbsp; "
				    "<span style='color:%4'><b>%5</b></span></div>",
				    "<div><b>%1</b> <span style='color:#8d93a5'>Track %2%3</span> &nbsp; <span style='color:%4'><b>%5</b></span></div>"))
				.arg(name)
				.arg(spur)
				.arg(vod ? QString(" · VOD %1").arg(vod) : QString())
				.arg(test ? QString("#00bcd4") : farbe(zst))
				.arg(test ? QString(TXT("Test – wird nicht gesendet", "Test – not sent"))
					  : zustand_text(zst));
		const char *f = obs_data_get_string(z, "fehler");
		if (f && *f && QString::fromUtf8(zst) != "live")
			html += QString("<div style='color:#ff5c5c; font-size:small'>%1</div>")
					.arg(QString::fromUtf8(f).toHtmlEscaped());
		obs_data_release(z);
	}
	if (!n)
		html = TXT("<span style='color:#8d93a5'>Keine Ziele eingeschaltet.</span>",
			   "<span style='color:#8d93a5'>No targets switched on.</span>");
	obs_data_array_release(liste);
	return html;
}

/* Ziele, die Tonspur `spur` bekommen (aus der Meldung des Servers) */
QString ziele_fuer_spur(obs_data_t *d, long long spur)
{
	QStringList namen;
	obs_data_array_t *liste = d ? obs_data_get_array(d, "ziele") : nullptr;
	const size_t n = liste ? obs_data_array_count(liste) : 0;
	for (size_t i = 0; i < n; i++) {
		obs_data_t *z = obs_data_array_item(liste, i);
		const QString name = QString::fromUtf8(obs_data_get_string(z, "name")).toHtmlEscaped();
		if (obs_data_get_int(z, "tonspur") == spur)
			namen << name;
		if (obs_data_get_int(z, "vodspur") == spur)
			namen << name + " (VOD)";
		obs_data_release(z);
	}
	obs_data_array_release(liste);
	return namen.join(", ");
}

/* ---------- Tonspuren verteilen (wie „Erweiterte Audioeigenschaften“) ---------- */

struct AudioQuelle {
	QString name;
	uint32_t mixer;
	bool aktiv;
};

bool audio_sammeln(void *p, obs_source_t *src)
{
	auto *liste = static_cast<std::vector<AudioQuelle> *>(p);
	if (!(obs_source_get_output_flags(src) & OBS_SOURCE_AUDIO))
		return true;
	liste->push_back({QString::fromUtf8(obs_source_get_name(src)), obs_source_get_audio_mixers(src),
			  obs_source_active(src)});
	return true;
}

void spur_umschalten(const QString &quelle, int spur, bool an)
{
	obs_source_t *src = obs_get_source_by_name(quelle.toUtf8().constData());
	if (!src)
		return;
	uint32_t m = obs_source_get_audio_mixers(src);
	m = an ? (m | (1u << spur)) : (m & ~(1u << spur));
	obs_source_set_audio_mixers(src, m);
	obs_source_release(src);
}

void verteilung_aktualisieren(Dock *d, obs_data_t *meldung)
{
	std::vector<AudioQuelle> quellen;
	obs_enum_sources(audio_sammeln, &quellen);
	std::sort(quellen.begin(), quellen.end(), [](const AudioQuelle &a, const AudioQuelle &b) {
		return a.name.compare(b.name, Qt::CaseInsensitive) < 0;
	});
	/* immer alle 6 Spuren von OBS; die an den Server gesendeten sind hervorgehoben */
	const int n = 6;
	const int gesendet = sb_ms_spuren();

	QString kennung = QString::number(gesendet);
	for (const auto &q : quellen)
		kennung += "\n" + q.name;

	if (kennung != d->raster_kennung) {
		d->raster_kennung = kennung;
		while (QLayoutItem *it = d->raster->takeAt(0)) {
			delete it->widget();
			delete it;
		}
		d->haken.clear();
		d->haken_quellen.clear();
		d->ziel_labels.clear();
		config_t *profil = obs_frontend_get_profile_config();
		for (int s = 0; s < n; s++) {
			const QString schluessel = QString("Track%1Name").arg(s + 1);
			const char *tn = profil ? config_get_string(profil, "AdvOut", schluessel.toUtf8().constData())
						: nullptr;
			const bool geht_raus = s < gesendet;
			auto *kopf = new QLabel(geht_raus ? QString("<b>%1</b>").arg(s + 1) : QString::number(s + 1),
						d->verteilung);
			kopf->setAlignment(Qt::AlignCenter);
			if (!geht_raus)
				kopf->setStyleSheet("color:#8d93a5");
			QString tip = tn && *tn ? QString::fromUtf8(tn)
						: QString(TXT("Spur %1", "Track %1")).arg(s + 1);
			tip += geht_raus ? TXT(" – geht an den Simulat-Streamer", " – goes to Simulat-Streamer")
					 : TXT(" – wird nicht an den Server gesendet", " – is not sent to the server");
			kopf->setToolTip(tip);
			d->raster->addWidget(kopf, 0, s + 1);
			auto *ziel = new QLabel(d->verteilung);
			ziel->setAlignment(Qt::AlignCenter);
			ziel->setStyleSheet("color:#8d93a5; font-size:small");
			ziel->setWordWrap(true);
			d->raster->addWidget(ziel, 1, s + 1);
			d->ziel_labels.push_back(ziel);
		}
		auto *gehtAn = new QLabel(TXT("geht an", "goes to"), d->verteilung);
		gehtAn->setStyleSheet("color:#8d93a5; font-size:small");
		d->raster->addWidget(gehtAn, 1, 0);
		int zeile = 2;
		for (const auto &q : quellen) {
			auto *name = new QLabel(q.name, d->verteilung);
			d->raster->addWidget(name, zeile, 0);
			std::vector<QCheckBox *> reihe;
			for (int s = 0; s < n; s++) {
				auto *cb = new QCheckBox(d->verteilung);
				cb->setToolTip(QString(TXT("%1 auf Tonspur %2", "%1 on audio track %2"))
						       .arg(q.name)
						       .arg(s + 1));
				const QString qn = q.name;
				QObject::connect(cb, &QCheckBox::toggled, d->verteilung,
						 [qn, s](bool an) { spur_umschalten(qn, s, an); });
				d->raster->addWidget(cb, zeile, s + 1, Qt::AlignCenter);
				reihe.push_back(cb);
			}
			d->haken.push_back(reihe);
			d->haken_quellen.push_back(q.name);
			zeile++;
		}
		d->raster->setColumnStretch(0, 1);
	}

	for (size_t k = 0; k < d->ziel_labels.size(); k++) {
		/* Ziele kurz untereinander, voller Text im Tooltip */
		const QString ziele = meldung ? ziele_fuer_spur(meldung, (int)k + 1) : QString();
		d->ziel_labels[k]->setText(ziele.isEmpty() ? QString("–") : QString(ziele).replace(", ", "\n"));
		d->ziel_labels[k]->setToolTip(ziele);
	}
	for (size_t i = 0; i < quellen.size() && i < d->haken.size(); i++) {
		auto *name = qobject_cast<QLabel *>(d->raster->itemAtPosition((int)i + 2, 0)->widget());
		if (name)
			name->setStyleSheet(quellen[i].aktiv ? "" : "color:#8d93a5");
		for (int s = 0; s < (int)d->haken[i].size(); s++) {
			QCheckBox *cb = d->haken[i][(size_t)s];
			const bool an = (quellen[i].mixer & (1u << s)) != 0;
			if (cb->isChecked() != an) {
				cb->blockSignals(true);
				cb->setChecked(an);
				cb->blockSignals(false);
			}
		}
	}
}

QString server_adresse(const QString &url)
{
	/* srt://host:port?…passphrase=… → host:port, Passwort nie anzeigen */
	QString t = url;
	if (t.startsWith("srt://"))
		t = t.mid(6);
	const int frage = t.indexOf('?');
	return frage >= 0 ? t.left(frage) : t;
}

void verbindung_aktualisieren(Dock *d)
{
	char url[1024];
	sb_ms_url(url, sizeof(url));
	const QString u = QString::fromUtf8(url);
	const bool pass = u.contains("passphrase=");
	const QString grau = "<span style='color:#8d93a5'>%1</span>";
	QString html = "<table cellspacing='0' cellpadding='2'>";
	auto zeile = [&](const QString &k, const QString &v) {
		html += QString("<tr><td>%1</td><td><b>%2</b></td></tr>").arg(grau.arg(k), v);
	};
	zeile("Server", u.isEmpty() ? QString(TXT("<i>noch nicht eingestellt</i>", "<i>not set up yet</i>"))
				    : server_adresse(u).toHtmlEscaped());
	zeile(TXT("Verschlüsselt", "Encrypted"),
	      pass ? TXT("ja (Passwort gesetzt)", "yes (password set)") : TXT("nein", "no"));
	zeile(TXT("Tonspuren", "Audio tracks"), QString::number(sb_ms_spuren()));
	zeile(TXT("Audio-Bitrate", "Audio bitrate"), QString("%1 kbps").arg(sb_ms_abitrate()));
	zeile(TXT("Mit „Stream starten“", "With “Start Streaming”"),
	      sb_ms_mit_stream() ? TXT("ja, startet und stoppt mit", "yes, starts and stops with it")
				 : TXT("nein, eigener Knopf", "no, separate button"));
	char text[256];
	sb_ms_video_text(text, sizeof(text));
	zeile(TXT("Bild", "Video"), QString::fromUtf8(text).toHtmlEscaped());
	sb_ms_gesendet(text, sizeof(text));
	if (text[0])
		zeile(TXT("Sendet gerade", "Currently sending"), QString::fromUtf8(text).toHtmlEscaped());
	html += "</table>";
	d->verbindung->setText(html);
}

/* Testergebnis vom Server: Bild und Pegel pro Tonspur */
QString test_html(obs_data_t *d)
{
	if (!d || QString::fromUtf8(obs_data_get_string(d, "eingang")) != "test")
		return TXT("<span style='color:#8d93a5'>Warte auf den Server …</span>",
			   "<span style='color:#8d93a5'>Waiting for the server …</span>");
	QString html = QString(TXT("<div><b>Server empfängt:</b> %1</div>", "<div><b>Server receives:</b> %1</div>"))
			       .arg(QString::fromUtf8(obs_data_get_string(d, "video")).toHtmlEscaped());
	obs_data_array_t *pegel = obs_data_get_array(d, "pegel");
	const size_t n = pegel ? obs_data_array_count(pegel) : 0;
	for (size_t i = 0; i < n; i++) {
		obs_data_t *x = obs_data_array_item(pegel, i);
		const bool da = obs_data_has_user_value(x, "value");
		const double lufs = obs_data_get_double(x, "value");
		obs_data_release(x);
		QString balken;
		const int stufen = da ? (int)((lufs + 60.0) / 5.0) : 0;
		for (int k = 0; k < 10; k++)
			balken += k < stufen ? "▮" : "▯";
		const bool stumm = !da || lufs < -60.0;
		html += QString(TXT("<div>Spur %1: <span style='color:%2'>%3</span> %4</div>",
				    "<div>Track %1: <span style='color:%2'>%3</span> %4</div>"))
				.arg(i + 1)
				.arg(stumm ? "#8d93a5" : "#2ecc71")
				.arg(balken)
				.arg(stumm ? QString(TXT("stumm", "silent")) : QString("%1 LUFS").arg(lufs, 0, 'f', 1));
	}
	obs_data_array_release(pegel);
	return html;
}

/* ---------- Stream-Ende (Abspann, Raid) ---------- */

void ende_aktualisieren(Dock *d, obs_data_t *meldung)
{
	obs_data_t *e = meldung ? obs_data_get_obj(meldung, "ende") : nullptr;
	const QString phase = e ? QString::fromUtf8(obs_data_get_string(e, "phase")) : QString();
	const QString ziel = e ? QString::fromUtf8(obs_data_get_string(e, "raidZiel")).toHtmlEscaped() : QString();
	const QString text = e ? QString::fromUtf8(obs_data_get_string(e, "meldung")).toHtmlEscaped() : QString();
	obs_data_release(e);
	QString html;
	if (phase == "abspann")
		html = TXT("<b>Abspann läuft</b>", "<b>End credits running</b>");
	else if (phase == "raid")
		html = QString(TXT("<b style='color:#a970ff'>Raid zu %1</b>",
				   "<b style='color:#a970ff'>Raid to %1</b>"))
			       .arg(ziel);
	else if (phase == "beendet")
		html = TXT("<b style='color:#ff5c5c'>Stream wird beendet</b>",
			   "<b style='color:#ff5c5c'>The stream is ending</b>");
	if (!text.isEmpty())
		html += (html.isEmpty() ? "" : "<br>") + QString("<span style='color:#8d93a5'>%1</span>").arg(text);
	d->ende->setText(html);
	d->ende->setVisible(!html.isEmpty());
	d->raidAbbrechen->setVisible(phase == "raid");
}

/* ---------- Titel, Spiel, Tags ---------- */

QString ergebnis_text(obs_data_t *e)
{
	if (!e)
		return QString();
	if (obs_data_get_bool(e, "laeuft"))
		return TXT("<span style='color:#f1c40f'>Wird gesetzt …</span>",
			   "<span style='color:#f1c40f'>Being set …</span>");
	QStringList teile;
	const char *namen[][2] = {{"twitch", "Twitch"}, {"youtube", "YouTube"}, {"kick", "Kick"}};
	for (auto &n : namen) {
		if (!obs_data_has_user_value(e, n[0]))
			continue;
		const QString r = QString::fromUtf8(obs_data_get_string(e, n[0]));
		if (r.startsWith("ok"))
			teile << QString("<span style='color:#2ecc71'>%1 ✓</span>").arg(n[1]);
		else if (r.contains("beim Start") || r.contains("stream starts"))
			/* YouTube ohne laufenden Stream: wird beim nächsten Start nachgeholt, kein Fehler */
			teile << QString(TXT("<span style='color:#f1c40f'>%1: wird beim Streamstart gesetzt</span>",
					     "<span style='color:#f1c40f'>%1: is set when the stream starts</span>"))
					 .arg(n[1]);
		else
			teile << QString("<span style='color:#ff5c5c'>%1: %2</span>").arg(n[1], r.toHtmlEscaped());
	}
	return teile.join(" &nbsp; ");
}

void streaminfo_aktualisieren(Dock *d, obs_data_t *meldung)
{
	const bool frei = !d->titel->hasFocus() && !d->spiel->hasFocus() && !d->tags->hasFocus();
	/* nach dem Senden 10 s warten, bis der Server die neuen Werte meldet */
	if (d->info_bearbeitet && d->info_gesendet && os_gettime_ns() - d->info_gesendet > 10000000000ULL)
		d->info_bearbeitet = false;
	if (meldung && frei && !d->info_bearbeitet) {
		auto setzen = [](QLineEdit *f, const char *wert) {
			const QString w = QString::fromUtf8(wert ? wert : "");
			if (f->text() != w)
				f->setText(w);
		};
		setzen(d->titel, obs_data_get_string(meldung, "titel"));
		setzen(d->spiel, obs_data_get_string(meldung, "spiel"));
		setzen(d->tags, obs_data_get_string(meldung, "tags"));
	}
	obs_data_t *e = meldung ? obs_data_get_obj(meldung, "infoErgebnis") : nullptr;
	const QString t = ergebnis_text(e);
	obs_data_release(e);
	d->infoErgebnis->setText(t);
	d->infoErgebnis->setVisible(!t.isEmpty());
	d->infoKnopf->setEnabled(meldung != nullptr);
}

void streaminfo_senden(Dock *d)
{
	const QByteArray titel = d->titel->text().trimmed().toUtf8();
	const QByteArray spiel = d->spiel->text().trimmed().toUtf8();
	const QByteArray tags = d->tags->text().trimmed().toUtf8();
	if (!sb_ms_streaminfo_senden(titel.constData(), spiel.constData(), tags.constData())) {
		d->infoErgebnis->setText(TXT("<span style='color:#ff5c5c'>Nicht gesendet: obs-websocket fehlt.</span>",
					     "<span style='color:#ff5c5c'>Not sent: obs-websocket is missing.</span>"));
		d->infoErgebnis->setVisible(true);
		return;
	}
	d->info_bearbeitet = true;
	d->info_gesendet = os_gettime_ns();
	d->infoErgebnis->setText(TXT("<span style='color:#f1c40f'>Wird gesetzt …</span>",
				     "<span style='color:#f1c40f'>Being set …</span>"));
	d->infoErgebnis->setVisible(true);
}

void aktualisieren(Dock *d)
{
	const bool an = sb_ms_aktiv();
	const bool neu = sb_ms_verbindet();
	const uint64_t jetzt = os_gettime_ns();
	const uint64_t bytes = sb_ms_bytes();
	if (an && d->letzte_zeit && bytes >= d->letzte_bytes && jetzt > d->letzte_zeit) {
		const double sek = (double)(jetzt - d->letzte_zeit) / 1e9;
		const double k = (double)(bytes - d->letzte_bytes) * 8.0 / 1000.0 / sek;
		d->kbps = d->kbps > 0 ? d->kbps * 0.6 + k * 0.4 : k;
	} else if (!an) {
		d->kbps = 0;
	}
	d->letzte_bytes = bytes;
	d->letzte_zeit = jetzt;

	QString punkt, titel;
	if (an && neu) {
		punkt = "#f1c40f";
		titel = TXT("Verbindet neu …", "Reconnecting …");
	} else if (an && sb_ms_test()) {
		punkt = "#00bcd4";
		titel = "TEST";
	} else if (an) {
		punkt = "#ff3b3b";
		titel = "LIVE";
	} else {
		punkt = "#8d93a5";
		titel = TXT("Aus", "Off");
	}
	d->kopf->setText(QString("<span style='color:%1; font-size:20px'>●</span> "
				 "<span style='font-size:18px; font-weight:700'>%2</span> &nbsp; "
				 "<span style='font-size:18px'>%3</span>")
				 .arg(punkt, titel, an ? dauer(sb_ms_seit()) : QString()));

	const int spuren = sb_ms_spuren();
	QString info =
		QString(spuren == 1 ? TXT("%1 Tonspur", "%1 audio track") : TXT("%1 Tonspuren", "%1 audio tracks"))
			.arg(spuren);
	if (an)
		info = QString("%1 kbit/s · ").arg((int)d->kbps) + info;
	if (obs_frontend_recording_active())
		info += TXT(" · Aufnahme läuft", " · recording");
	else if (sb_ms_mit_aufnahme())
		info += TXT(" · nimmt beim Start auf", " · records on start");
	if (!sb_ms_eingestellt())
		info += TXT(" · noch nicht eingestellt (im Simulat-Streamer-Tab Multistream speichern)",
			    " · not set up yet (save in the Multistream tab of Simulat-Streamer)");
	d->info->setText(info);

	obs_data_t *meldung = server_meldung();
	d->ziele->setText(ziele_html(meldung));
	ende_aktualisieren(d, meldung);
	verteilung_aktualisieren(d, meldung);
	verbindung_aktualisieren(d);
	const bool test = sb_ms_test();
	d->test->setVisible(test);
	if (test)
		d->test->setText(test_html(meldung));
	streaminfo_aktualisieren(d, meldung);
	obs_data_release(meldung);

	char f[512];
	sb_ms_fehler_dock(f, sizeof(f));
	d->fehler->setText(QString::fromUtf8(f));
	d->fehler->setVisible(f[0] != 0);

	d->testKnopf->setVisible(!an);
	if (an && sb_ms_test()) {
		d->knopf->setText(TXT("■  Test beenden", "■  End test"));
		d->knopf->setStyleSheet("QPushButton { background:#00838f; color:white; font-weight:bold; }");
	} else if (an) {
		d->knopf->setText(TXT("■  Multistream stoppen", "■  Stop multistream"));
		d->knopf->setStyleSheet("QPushButton { background:#c0392b; color:white; font-weight:bold; }");
	} else {
		d->knopf->setText(TXT("▶  Multistream starten", "▶  Start multistream"));
		d->knopf->setStyleSheet("QPushButton { background:#00bcd4; color:#001; font-weight:bold; }");
	}
}

} // namespace

extern "C" void sb_dock_anlegen(void)
{
	auto *d = new Dock();
	d->w = new QWidget();
	d->w->setObjectName("streambotMultistreamDock");
	auto *lay = new QVBoxLayout(d->w);

	d->kopf = new QLabel(d->w);
	d->kopf->setTextFormat(Qt::RichText);
	d->info = new QLabel(d->w);
	d->info->setWordWrap(true);
	d->info->setStyleSheet("color:#8d93a5");
	auto *infoTitel = new QLabel(TXT("<b>Titel, Spiel und Tags</b>", "<b>Title, game and tags</b>"), d->w);
	auto *infoBox = new QWidget(d->w);
	auto *form = new QFormLayout(infoBox);
	form->setContentsMargins(0, 0, 0, 0);
	d->titel = new QLineEdit(infoBox);
	d->titel->setMaxLength(140);
	d->titel->setPlaceholderText(TXT("Streamtitel", "Stream title"));
	d->spiel = new QLineEdit(infoBox);
	d->spiel->setPlaceholderText(TXT("z. B. EVE Online", "e.g. EVE Online"));
	d->tags = new QLineEdit(infoBox);
	d->tags->setPlaceholderText(TXT("mit Komma getrennt, höchstens 10", "separated by commas, 10 at most"));
	form->addRow(TXT("Titel", "Title"), d->titel);
	form->addRow(TXT("Spiel", "Game"), d->spiel);
	form->addRow("Tags", d->tags);
	d->infoKnopf = new QPushButton(TXT("Für alle Plattformen übernehmen", "Apply to all platforms"), d->w);
	d->infoKnopf->setToolTip(TXT(
		"Setzt Titel, Spiel und Tags auf Twitch und – wenn im Simulat-Streamer "
		"verbunden – auf YouTube und Kick.",
		"Sets title, game and tags on Twitch and – if connected in Simulat-Streamer – on YouTube and Kick."));
	d->infoErgebnis = new QLabel(d->w);
	d->infoErgebnis->setTextFormat(Qt::RichText);
	d->infoErgebnis->setWordWrap(true);
	d->infoErgebnis->setVisible(false);
	for (QLineEdit *f : {d->titel, d->spiel, d->tags}) {
		QObject::connect(f, &QLineEdit::textEdited, d->w, [d]() {
			d->info_bearbeitet = true;
			d->info_gesendet = 0;
		});
		QObject::connect(f, &QLineEdit::returnPressed, d->w, [d]() { streaminfo_senden(d); });
	}
	QObject::connect(d->infoKnopf, &QPushButton::clicked, d->w, [d]() { streaminfo_senden(d); });
	auto *linieInfo = new QFrame(d->w);
	linieInfo->setFrameShape(QFrame::HLine);
	d->knopf = new QPushButton(d->w);
	d->knopf->setMinimumHeight(40);
	d->testKnopf = new QPushButton(TXT("Test: nur bis zum Server senden", "Test: send only to the server"), d->w);
	d->testKnopf->setToolTip(TXT(
		"Schickt Bild und Ton an den Simulat-Streamer, aber nicht an Twitch, YouTube oder Kick. "
		"Der Server zeigt, was ankommt, und den Pegel jeder Tonspur.",
		"Sends video and audio to Simulat-Streamer, but not to Twitch, YouTube or Kick. The server shows what arrives and the level of every audio track."));
	d->test = new QLabel(d->w);
	d->test->setTextFormat(Qt::RichText);
	d->test->setWordWrap(true);
	d->test->setVisible(false);
	d->fehler = new QLabel(d->w);
	d->fehler->setWordWrap(true);
	d->fehler->setStyleSheet("color:#ff5c5c");
	d->fehler->setVisible(false);
	d->ende = new QLabel(d->w);
	d->ende->setTextFormat(Qt::RichText);
	d->ende->setWordWrap(true);
	d->ende->setVisible(false);
	d->raidAbbrechen = new QPushButton(TXT("Raid abbrechen", "Cancel raid"), d->w);
	d->raidAbbrechen->setVisible(false);
	QObject::connect(d->raidAbbrechen, &QPushButton::clicked, d->w,
			 []() { sb_ms_raid_senden("raidAbbrechen", ""); });
	auto *linie = new QFrame(d->w);
	linie->setFrameShape(QFrame::HLine);
	auto *zieleTitel = new QLabel(TXT("<b>Ziele</b>", "<b>Targets</b>"), d->w);
	d->ziele = new QLabel(d->w);
	d->ziele->setTextFormat(Qt::RichText);
	d->ziele->setWordWrap(true);

	lay->addWidget(d->kopf);
	lay->addWidget(d->info);
	lay->addWidget(d->knopf);
	lay->addWidget(d->testKnopf);
	lay->addWidget(d->test);
	lay->addWidget(d->fehler);
	lay->addWidget(d->ende);
	lay->addWidget(d->raidAbbrechen);
	lay->addWidget(linieInfo);
	lay->addWidget(infoTitel);
	lay->addWidget(infoBox);
	lay->addWidget(d->infoKnopf);
	lay->addWidget(d->infoErgebnis);
	lay->addWidget(linie);
	lay->addWidget(zieleTitel);
	lay->addWidget(d->ziele);
	lay->addStretch(1);

	QObject::connect(d->knopf, &QPushButton::clicked, d->w, [d]() {
		if (sb_ms_aktiv()) {
			if (!sb_ms_test() &&
			    QMessageBox::question(d->w, "Simulat-Streamer Multistream",
						  TXT("Multistream wirklich stoppen?",
						      "Really stop the multistream?")) != QMessageBox::Yes)
				return;
			sb_ms_stoppen();
		} else {
			sb_ms_starten(false);
		}
		aktualisieren(d);
	});
	QObject::connect(d->testKnopf, &QPushButton::clicked, d->w, [d]() {
		if (!sb_ms_aktiv())
			sb_ms_starten(true);
		aktualisieren(d);
	});

	auto *timer = new QTimer(d->w);
	QObject::connect(timer, &QTimer::timeout, d->w, [d]() { aktualisieren(d); });
	timer->start(1000);
	QObject::connect(d->w, &QObject::destroyed, [d]() { delete d; });

	/* Reiter „Einstellungen“: Verbindung (vom Server) und Tonspuren verteilen */
	auto *einst = new QWidget();
	auto *el = new QVBoxLayout(einst);
	auto *vbTitel = new QLabel(TXT("<b>Verbindung</b>", "<b>Connection</b>"), einst);
	d->verbindung = new QLabel(einst);
	d->verbindung->setTextFormat(Qt::RichText);
	d->verbindung->setWordWrap(true);
	auto *vbInfo = new QLabel(
		TXT("Diese Werte kommen vom Simulat-Streamer. Ändern kannst du sie in der Weboberfläche "
		    "im Tab „Multistream“ (dort speichern, während OBS verbunden ist).",
		    "These values come from Simulat-Streamer. You can change them in the web interface in the “Multistream” tab (save there while OBS is connected)."),
		einst);
	vbInfo->setWordWrap(true);
	vbInfo->setStyleSheet("color:#8d93a5");
	auto *aufnahme = new QCheckBox(
		TXT("Beim Multistream-Start auch aufnehmen", "Also record when the multistream starts"), einst);
	aufnahme->setToolTip(TXT(
		"Startet die OBS-Aufnahme mit dem Multistream und stoppt sie wieder mit ihm. "
		"Beim Test wird nicht aufgenommen. Spuren und Qualität: OBS-Einstellungen → Ausgabe → Aufnahme.",
		"Starts the OBS recording with the multistream and stops it again together with it. Tests are not recorded. Tracks and quality: OBS settings → Output → Recording."));
	aufnahme->setChecked(sb_ms_mit_aufnahme());
	QObject::connect(aufnahme, &QCheckBox::toggled, einst, [](bool an) { sb_ms_mit_aufnahme_setzen(an); });
	auto *linie3 = new QFrame(einst);
	linie3->setFrameShape(QFrame::HLine);
	auto *vTitel = new QLabel(TXT("<b>Tonspuren verteilen</b>", "<b>Assign audio tracks</b>"), einst);
	auto *vInfo = new QLabel(
		TXT("Häkchen = Quelle ist auf dieser Tonspur (wie in OBS unter „Erweiterte "
		    "Audioeigenschaften“). Fette Spurnummern gehen an den Server. Graue Quelle = gerade in keiner "
		    "aktiven Szene.",
		    "Tick = the source is on this audio track (as in OBS under “Advanced Audio Properties”). Bold track numbers go to the server. Grey source = currently in no active scene."),
		einst);
	vInfo->setWordWrap(true);
	vInfo->setStyleSheet("color:#8d93a5");
	d->verteilung = new QWidget(einst);
	d->raster = new QGridLayout(d->verteilung);
	d->raster->setContentsMargins(0, 0, 0, 0);
	el->addWidget(vbTitel);
	el->addWidget(d->verbindung);
	el->addWidget(vbInfo);
	el->addWidget(aufnahme);
	el->addWidget(linie3);
	el->addWidget(vTitel);
	el->addWidget(vInfo);
	el->addWidget(d->verteilung);
	el->addStretch(1);

	auto rollbar = [](QWidget *seite) {
		auto *r = new QScrollArea();
		r->setWidgetResizable(true);
		r->setFrameShape(QFrame::NoFrame);
		r->setWidget(seite);
		return r;
	};
	auto *reiter = new QTabWidget();
	reiter->setObjectName("streambotMultistreamDockReiter");
	reiter->addTab(rollbar(d->w), "Info");
	reiter->addTab(rollbar(einst), TXT("Einstellungen", "Settings"));
	aktualisieren(d);
	if (!obs_frontend_add_dock_by_id("streambot_multistream", "Simulat-Streamer Multistream", reiter))
		blog(LOG_WARNING, "[streambot-multistream] Dock konnte nicht angelegt werden");
}

/* ---------- Raid-Fenster (beim Wechsel in die Abspann-Szene, vom Server angestoßen) ---------- */

extern "C" void sb_raid_fenster_zeigen(const char *json)
{
	static QPointer<QDialog> offen;
	if (offen)
		offen->close();
	obs_data_t *d = obs_data_create_from_json(json ? json : "{}");
	auto *haupt = static_cast<QWidget *>(obs_frontend_get_main_window());
	auto *dlg = new QDialog(haupt);
	offen = dlg;
	dlg->setAttribute(Qt::WA_DeleteOnClose);
	dlg->setWindowTitle("Simulat-Streamer – Raid");
	dlg->setMinimumWidth(420);
	auto *lay = new QVBoxLayout(dlg);
	auto *titel = new QLabel(TXT("<b style='font-size:16px'>Wen möchtest du raiden?</b>",
				     "<b style='font-size:16px'>Who would you like to raid?</b>"),
				 dlg);
	auto *liste = new QListWidget(dlg);
	obs_data_array_t *vs = d ? obs_data_get_array(d, "vorschlaege") : nullptr;
	const size_t n = vs ? obs_data_array_count(vs) : 0;
	for (size_t i = 0; i < n; i++) {
		obs_data_t *v = obs_data_array_item(vs, i);
		const QString name = QString::fromUtf8(obs_data_get_string(v, "name"));
		const QString spiel = QString::fromUtf8(obs_data_get_string(v, "spiel"));
		auto *it = new QListWidgetItem(
			QString(TXT("%1 – %2 (%3 Zuschauer)", "%1 – %2 (%3 viewers)"))
				.arg(name, spiel.isEmpty() ? QString(TXT("ohne Kategorie", "no category")) : spiel)
				.arg(obs_data_get_int(v, "zuschauer")),
			liste);
		it->setData(Qt::UserRole, QString::fromUtf8(obs_data_get_string(v, "login")));
		it->setToolTip(QString::fromUtf8(obs_data_get_string(v, "titel")));
		obs_data_release(v);
	}
	obs_data_array_release(vs);
	auto *leer = new QLabel(
		TXT("Keiner deiner bekannten Streamer (Shoutout-Liste) ist gerade live. "
		    "Gib den Kanal unten ein.",
		    "None of your known streamers (shoutout list) is live right now. Enter the channel below."),
		dlg);
	leer->setWordWrap(true);
	leer->setStyleSheet("color:#8d93a5");
	leer->setVisible(n == 0);
	liste->setVisible(n > 0);
	auto *eingabe = new QLineEdit(dlg);
	eingabe->setPlaceholderText(
		TXT("oder Kanalname eingeben, z. B. areadox", "or enter a channel name, e.g. areadox"));
	const QString hinweis = d ? QString::fromUtf8(obs_data_get_string(d, "hinweis")) : QString();
	obs_data_release(d);
	auto *hinweisLabel = new QLabel(hinweis, dlg);
	hinweisLabel->setWordWrap(true);
	hinweisLabel->setStyleSheet("color:#8d93a5");
	hinweisLabel->setVisible(!hinweis.isEmpty());
	auto *knoepfe = new QHBoxLayout();
	auto *raid = new QPushButton(TXT("Raid starten", "Start raid"), dlg);
	raid->setDefault(true);
	raid->setStyleSheet("QPushButton { background:#9146ff; color:white; font-weight:bold; padding:6px 14px; }");
	auto *keiner = new QPushButton(TXT("Kein Raid", "No raid"), dlg);
	knoepfe->addStretch(1);
	knoepfe->addWidget(keiner);
	knoepfe->addWidget(raid);
	lay->addWidget(titel);
	lay->addWidget(liste);
	lay->addWidget(leer);
	lay->addWidget(eingabe);
	lay->addWidget(hinweisLabel);
	lay->addLayout(knoepfe);
	if (n > 0)
		liste->setCurrentRow(0);

	auto losschicken = [dlg, liste, eingabe]() {
		QString ziel = eingabe->text().trimmed();
		if (ziel.isEmpty() && liste->currentItem())
			ziel = liste->currentItem()->data(Qt::UserRole).toString();
		if (ziel.isEmpty()) {
			eingabe->setFocus();
			return;
		}
		sb_ms_raid_senden("raid", ziel.toUtf8().constData());
		dlg->close();
	};
	QObject::connect(raid, &QPushButton::clicked, dlg, losschicken);
	QObject::connect(eingabe, &QLineEdit::returnPressed, dlg, losschicken);
	QObject::connect(liste, &QListWidget::itemDoubleClicked, dlg, losschicken);
	QObject::connect(eingabe, &QLineEdit::textChanged, dlg, [liste](const QString &t) {
		if (!t.trimmed().isEmpty())
			liste->clearSelection();
	});
	QObject::connect(keiner, &QPushButton::clicked, dlg, [dlg]() {
		sb_ms_raid_senden("keinRaid", "");
		dlg->close();
	});
	dlg->show();
	dlg->raise();
	dlg->activateWindow();
}
