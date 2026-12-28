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
#include <deque>
#include <map>
#include <memory>
#include <vector>

#include <QCheckBox>
#include <QColor>
#include <QComboBox>
#include <QDateTime>
#include <QDesktopServices>
#include <QDialog>
#include <QHBoxLayout>
#include <QImage>
#include <QListWidget>
#include <QPointer>
#include <QFrame>
#include <QGridLayout>
#include <QFormLayout>
#include <QLabel>
#include <QLineEdit>
#include <QMessageBox>
#include <QPixmap>
#include <QPushButton>
#include <QRegularExpression>
#include <QScrollArea>
#include <QScrollBar>
#include <QTabWidget>
#include <QTextDocument>
#include <QTextEdit>
#include <QString>
#include <QStringList>
#include <QTimer>
#include <QUrl>
#include <QVBoxLayout>
#include <QWidget>

#include "streambot.h"

namespace {

/* In html steht für jedes Emote EMOTE_AN Kennung EMOTE_NAME Name EMOTE_AUS. Erst beim Zeichnen
   wird daraus das Bild oder, solange es fehlt, der Name. */
struct ChatZeile {
	QString plattform, id, nutzer, html;
};
const QChar EMOTE_AN(1), EMOTE_NAME(2), EMOTE_AUS(3);

struct Emote {
	/* mehrere Bilder = animiert, bis[i] = Ende von Bild i in ms */
	std::vector<QPixmap> bilder;
	std::vector<int> bis;
	size_t zeigt = 0;
};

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
	QPushButton *checkKnopf = nullptr;
	QLabel *test = nullptr;
	QLabel *ziele = nullptr;
	/* Stream-Ende mit dem Abspann (Raid, Beenden) */
	QLabel *ende = nullptr;
	QPushButton *raidJetzt = nullptr;
	QPushButton *raidAbbrechen = nullptr;
	QString kanal;
	QLabel *fehler = nullptr;
	/* Häkchen-Tabelle: Quellen × Tonspuren */
	QWidget *verteilung = nullptr;
	QGridLayout *raster = nullptr;
	QString raster_kennung;
	std::vector<std::vector<QCheckBox *>> haken;
	std::vector<QString> haken_quellen;
	std::vector<QLabel *> ziel_labels;
	QLabel *verbindung = nullptr;
	/* Reiter „Chat“ */
	QTextEdit *chat = nullptr;
	QLabel *chatStand = nullptr;
	QComboBox *chatZiel = nullptr;
	QLineEdit *chatText = nullptr;
	QPushButton *chatKnopf = nullptr;
	std::deque<ChatZeile> chat_zeilen;
	QString chat_kanaele;
	uint64_t chat_zeit = 0;
	std::map<QString, Emote> emotes;
	/* neue Nachrichten ins Bild rollen, bis man selbst nach oben rollt */
	bool chat_folgen = true;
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

/* Den Countdown überspringt nur Twitchs eigener Knopf „Jetzt raiden“, die Twitch-API kann es nicht.
   Er steht im Chat des eigenen Kanals, deshalb kommt der als eigenes Fenster im Browser. */
bool kanal_gueltig(const QString &kanal)
{
	static const QRegularExpression muster("^[A-Za-z0-9_]{1,25}$");
	return muster.match(kanal).hasMatch();
}

void twitch_chat_oeffnen(const QString &kanal)
{
	if (kanal_gueltig(kanal))
		QDesktopServices::openUrl(QUrl(QString("https://www.twitch.tv/popout/%1/chat?popout=").arg(kanal)));
}

/* Im Stream-Manager steht „Jetzt raiden“ oben im Chat, falls es im Chat-Fenster fehlt */
void twitch_manager_oeffnen(const QString &kanal)
{
	if (kanal_gueltig(kanal))
		QDesktopServices::openUrl(QUrl(QString("https://dashboard.twitch.tv/u/%1/stream-manager").arg(kanal)));
}

/* Letzter Stand vom Server (kommt mit „melden“), damit das Raid-Fenster den Countdown zeigen kann */
struct EndeStand {
	QString phase;
	QString meldung;
	QString kanal;
	long long rest = -1; /* Sekunden bis Twitch von selbst raidet, -1 = unbekannt */
	uint64_t zeit_ns = 0;
};
static EndeStand ende_stand;

void ende_aktualisieren(Dock *d, obs_data_t *meldung)
{
	obs_data_t *e = meldung ? obs_data_get_obj(meldung, "ende") : nullptr;
	const QString phase = e ? QString::fromUtf8(obs_data_get_string(e, "phase")) : QString();
	const QString ziel = e ? QString::fromUtf8(obs_data_get_string(e, "raidZiel")).toHtmlEscaped() : QString();
	const QString roh = e ? QString::fromUtf8(obs_data_get_string(e, "meldung")) : QString();
	const QString text = roh.toHtmlEscaped();
	d->kanal = e ? QString::fromUtf8(obs_data_get_string(e, "kanal")) : QString();
	const long long rest = e && obs_data_has_user_value(e, "raidRest") ? obs_data_get_int(e, "raidRest") : -1;
	obs_data_release(e);
	ende_stand.phase = phase;
	ende_stand.meldung = roh;
	ende_stand.kanal = d->kanal;
	ende_stand.rest = rest;
	ende_stand.zeit_ns = os_gettime_ns();
	QString html;
	if (phase == "abspann")
		html = TXT("<b>Abspann läuft</b>", "<b>End credits running</b>");
	else if (phase == "raid")
		html = QString(TXT("<b style='color:#a970ff'>Raid zu %1</b>",
				   "<b style='color:#a970ff'>Raid to %1</b>"))
			       .arg(ziel) +
		       (rest >= 0 ? QString(TXT(" – startet in %1 s", " – starts in %1 s")).arg(rest) : QString());
	else if (phase == "beendet")
		html = TXT("<b style='color:#ff5c5c'>Stream wird beendet</b>",
			   "<b style='color:#ff5c5c'>The stream is ending</b>");
	if (!text.isEmpty())
		html += (html.isEmpty() ? "" : "<br>") + QString("<span style='color:#8d93a5'>%1</span>").arg(text);
	d->ende->setText(html);
	d->ende->setVisible(!html.isEmpty());
	d->raidJetzt->setVisible(phase == "raid" && kanal_gueltig(d->kanal));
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

/* ---------- Chat ---------- */

const size_t CHAT_MAX = 200;
/* fürs Einsortieren neuer Nachrichten (sb_dock_chat) */
Dock *chat_dock = nullptr;

const char *plattform_name(const QString &p)
{
	return p == "twitch" ? "Twitch" : p == "youtube" ? "YouTube" : "Kick";
}

QString plattform_marke(const QString &p)
{
	const char *grund = p == "twitch" ? "#9146ff" : p == "youtube" ? "#d3002b" : "#53fc18";
	const char *schrift = p == "kick" ? "#000000" : "#ffffff";
	const char *kurz = p == "twitch" ? "TW" : p == "youtube" ? "YT" : "KI";
	return QString("<span style='background-color:%1; color:%2; font-size:small'><b>&nbsp;%3&nbsp;</b></span>")
		.arg(grund, schrift, kurz);
}

/* Namensfarbe wie im Chat, aber auf dem Hintergrund des OBS-Designs lesbar */
QString namensfarbe(const QString &wunsch, const QString &name, const QColor &grund)
{
	static const char *ersatz[] = {"#ff7f50", "#5cd6ff", "#9dff6b", "#ffd34d",
				       "#ff8ad8", "#b79bff", "#5dffc3", "#ff9d9d"};
	QColor c(wunsch);
	if (wunsch.isEmpty() || !c.isValid()) {
		uint32_t h = 0;
		for (const QChar z : name)
			h = h * 31 + z.unicode();
		c = QColor(ersatz[h % 8]);
	}
	const bool dunkel = qGray(grund.rgb()) < 128;
	for (int i = 0; i < 20 && (dunkel ? qGray(c.rgb()) < 130 : qGray(c.rgb()) > 110); i++) {
		const int ziel = dunkel ? 255 : 0;
		c = QColor(c.red() + (ziel - c.red()) / 5, c.green() + (ziel - c.green()) / 5,
			   c.blue() + (ziel - c.blue()) / 5);
	}
	return c.name();
}

/* Text mit Emotes: teile = [{t: Text}, {t: Name, k: Kennung}] */
QString chat_teile(obs_data_t *e)
{
	QString html;
	obs_data_array_t *teile = obs_data_get_array(e, "teile");
	const size_t n = teile ? obs_data_array_count(teile) : 0;
	for (size_t i = 0; i < n; i++) {
		obs_data_t *t = obs_data_array_item(teile, i);
		QString text = QString::fromUtf8(obs_data_get_string(t, "t")).toHtmlEscaped();
		text.remove(EMOTE_AN).remove(EMOTE_NAME).remove(EMOTE_AUS);
		const QString k = QString::fromUtf8(obs_data_get_string(t, "k"));
		obs_data_release(t);
		html += k.isEmpty() ? text : EMOTE_AN + k + EMOTE_NAME + text + EMOTE_AUS;
	}
	obs_data_array_release(teile);
	return html;
}

QString chat_html(Dock *d, obs_data_t *e)
{
	auto feld = [e](const char *k) {
		return QString::fromUtf8(obs_data_get_string(e, k)).simplified().toHtmlEscaped();
	};
	const QString zeit = QDateTime::fromSecsSinceEpoch(obs_data_get_int(e, "zeit")).toString("HH:mm");
	QString html = QString("<span style='color:#8d93a5; font-size:small'>%1</span> ").arg(zeit);
	const QString text = feld("text");
	if (QString::fromUtf8(obs_data_get_string(e, "art")) == "hinweis")
		return html + QString("<span style='color:%1'>%2</span>")
				      .arg(obs_data_get_bool(e, "fehler") ? "#ff5c5c" : "#8d93a5", text);
	html += plattform_marke(QString::fromUtf8(obs_data_get_string(e, "p"))) + " ";
	const QString teile = chat_teile(e);
	const long long rolle = obs_data_get_int(e, "rolle");
	if (rolle == 2 || rolle == 3)
		html += QString("<span style='color:%1; font-size:small'><b>%2</b></span> ")
				.arg(rolle == 3 ? "#2ecc71" : "#e056c1", rolle == 3 ? "MOD" : "VIP");
	const QString name = feld("name");
	html += QString("<span style='color:%1'><b>%2</b></span>")
			.arg(namensfarbe(feld("farbe"), name, d->chat->palette().color(QPalette::Base)), name);
	const QString betrag = feld("betrag");
	if (!betrag.isEmpty())
		html += " <span style='background-color:#f1c40f; color:#000000'><b>&nbsp;" + betrag +
			"&nbsp;</b></span>";
	if (!teile.isEmpty())
		html += ": " + teile;
	else if (!text.isEmpty())
		html += ": " + text;
	return html;
}

QUrl emote_url(const QString &kennung)
{
	return QUrl("emote:" + kennung);
}

/* Platzhalter durch Bilder ersetzen, soweit sie schon da sind */
QString mit_emotes(Dock *d, const QString &html)
{
	static const QRegularExpression muster("\x01([^\x02]*)\x02([^\x03]*)\x03");
	QString raus;
	qsizetype ab = 0;
	auto treffer = muster.globalMatch(html);
	while (treffer.hasNext()) {
		const auto t = treffer.next();
		raus += html.mid(ab, t.capturedStart() - ab);
		ab = t.capturedEnd();
		const auto e = d->emotes.find(t.captured(1));
		if (e == d->emotes.end()) {
			raus += t.captured(2);
			continue;
		}
		const QSizeF g = e->second.bilder[0].deviceIndependentSize();
		raus += QString("<img src='%1' width='%2' height='%3' title='%4' style='vertical-align:middle'>")
				.arg(emote_url(t.captured(1)).toString())
				.arg(qRound(g.width()))
				.arg(qRound(g.height()))
				.arg(t.captured(2));
	}
	return raus + html.mid(ab);
}

void emote_zeigen(Dock *d, const QString &kennung, const Emote &e)
{
	d->chat->document()->addResource(QTextDocument::ImageResource, emote_url(kennung), e.bilder[e.zeigt]);
}

/* {k: Kennung, png: alle Einzelbilder untereinander, ms: [{ms}] Dauer je Bild} */
bool emote_lesen(Dock *d, obs_data_t *b)
{
	const QString kennung = QString::fromUtf8(obs_data_get_string(b, "k"));
	const QImage streifen =
		QImage::fromData(QByteArray::fromBase64(QByteArray(obs_data_get_string(b, "png"))), "PNG");
	obs_data_array_t *ms = obs_data_get_array(b, "ms");
	const int n = ms ? (int)obs_data_array_count(ms) : 0;
	Emote e;
	if (!kennung.isEmpty() && !streifen.isNull() && n > 0 && streifen.height() >= n) {
		const int h = streifen.height() / n;
		const qreal dichte = d->chat->devicePixelRatioF();
		const int ziel = qRound(d->chat->fontMetrics().height() * 1.6 * dichte);
		int zeit = 0;
		for (int i = 0; i < n; i++) {
			QImage bild = streifen.copy(0, i * h, streifen.width(), h)
					      .scaledToHeight(ziel, Qt::SmoothTransformation);
			bild.setDevicePixelRatio(dichte);
			obs_data_t *x = obs_data_array_item(ms, i);
			zeit += std::max(20, (int)obs_data_get_int(x, "ms"));
			obs_data_release(x);
			e.bilder.push_back(QPixmap::fromImage(bild));
			e.bis.push_back(zeit);
		}
		emote_zeigen(d, kennung, e);
		d->emotes[kennung] = std::move(e);
	}
	obs_data_array_release(ms);
	return d->emotes.count(kennung) > 0;
}

/* Animierte Emotes weiterschalten, nur solange man den Chat sieht */
void emotes_bewegen(Dock *d)
{
	if (!d->chat->isVisible())
		return;
	const uint64_t jetzt = os_gettime_ns() / 1000000ULL;
	bool neu = false;
	for (auto &[kennung, e] : d->emotes) {
		if (e.bilder.size() < 2)
			continue;
		const int stelle = (int)(jetzt % (uint64_t)e.bis.back());
		const size_t nr = std::upper_bound(e.bis.begin(), e.bis.end(), stelle) - e.bis.begin();
		if (nr == e.zeigt)
			continue;
		e.zeigt = nr;
		emote_zeigen(d, kennung, e);
		neu = true;
	}
	if (neu)
		d->chat->viewport()->update();
}

/* Alles neu zeichnen (nach dem Löschen von Nachrichten oder mit neuen Emotes), ohne die Stelle zu verlieren */
void chat_zeichnen(Dock *d)
{
	const bool folgen = d->chat_folgen;
	QScrollBar *rolle = d->chat->verticalScrollBar();
	const int stelle = rolle->value();
	d->chat->clear();
	/* clear() vergisst auch die Bilder */
	for (const auto &[kennung, e] : d->emotes)
		emote_zeigen(d, kennung, e);
	for (const auto &z : d->chat_zeilen)
		d->chat->append(mit_emotes(d, z.html));
	d->chat_folgen = folgen;
	rolle->setValue(folgen ? rolle->maximum() : stelle);
}

void chat_kanaele_zeigen(Dock *d, obs_data_t *daten)
{
	QStringList teile;
	QStringList schreibbar;
	obs_data_array_t *liste = obs_data_get_array(daten, "kanaele");
	const size_t n = liste ? obs_data_array_count(liste) : 0;
	for (size_t i = 0; i < n; i++) {
		obs_data_t *k = obs_data_array_item(liste, i);
		const QString id = QString::fromUtf8(obs_data_get_string(k, "id"));
		const bool liest = obs_data_get_bool(k, "liest");
		const bool schreibt = obs_data_get_bool(k, "schreibt");
		obs_data_release(k);
		if (schreibt)
			schreibbar << id;
		QString text = plattform_marke(id) + " " + plattform_name(id);
		if (!liest)
			text += id == "youtube"  ? TXT(": kein Chat offen", ": no chat open")
				: id == "twitch" ? TXT(": keine Verbindung", ": no connection")
				: schreibt       ? TXT(": nur schreiben", ": write only")
					   : TXT(": neu verbinden (Tab Multistream)", ": reconnect (Multistream tab)");
		teile << text;
	}
	obs_data_array_release(liste);
	d->chatStand->setText(teile.isEmpty() ? QString(TXT("Im Simulat-Streamer ist noch keine Plattform verbunden.",
							    "No platform is connected in Simulat-Streamer yet."))
					      : teile.join(" &nbsp; "));

	const QString kennung = schreibbar.join(",");
	if (kennung == d->chat_kanaele)
		return;
	d->chat_kanaele = kennung;
	const QString vorher = d->chatZiel->currentData().toString();
	d->chatZiel->clear();
	d->chatZiel->addItem(TXT("Alle", "All"), "alle");
	for (const auto &id : schreibbar)
		d->chatZiel->addItem(plattform_name(id), id);
	d->chatZiel->setCurrentIndex(std::max(0, d->chatZiel->findData(vorher)));
	d->chatZiel->setVisible(schreibbar.size() > 1);
	d->chatText->setEnabled(!schreibbar.isEmpty());
	d->chatKnopf->setEnabled(!schreibbar.isEmpty());
}

void chat_leeren(Dock *d)
{
	d->chat_zeilen.clear();
	d->chat_folgen = true;
	d->chat->clear();
	d->emotes.clear();
}

/* Neue Emote-Bilder; true, wenn eine gezeigte Nachricht darauf gewartet hat */
bool emotes_uebernehmen(Dock *d, obs_data_t *daten)
{
	if (obs_data_get_bool(daten, "bilderVergessen")) {
		for (auto e = d->emotes.begin(); e != d->emotes.end();) {
			const QString marke = EMOTE_AN + e->first + EMOTE_NAME;
			const bool da = std::any_of(d->chat_zeilen.begin(), d->chat_zeilen.end(),
						    [&](const ChatZeile &z) { return z.html.contains(marke); });
			e = da ? std::next(e) : d->emotes.erase(e);
		}
	}
	bool gewartet = false;
	obs_data_array_t *liste = obs_data_get_array(daten, "bilder");
	const size_t n = liste ? obs_data_array_count(liste) : 0;
	for (size_t i = 0; i < n; i++) {
		obs_data_t *b = obs_data_array_item(liste, i);
		const QString kennung = QString::fromUtf8(obs_data_get_string(b, "k"));
		const bool neu = d->emotes.count(kennung) == 0;
		if (emote_lesen(d, b) && neu) {
			const QString marke = EMOTE_AN + kennung + EMOTE_NAME;
			for (const auto &z : d->chat_zeilen)
				gewartet = gewartet || z.html.contains(marke);
		}
		obs_data_release(b);
	}
	obs_data_array_release(liste);
	return gewartet;
}

void chat_uebernehmen(Dock *d, obs_data_t *daten)
{
	d->chat_zeit = os_gettime_ns();
	chat_kanaele_zeigen(d, daten);
	if (obs_data_get_bool(daten, "neu"))
		chat_leeren(d);
	const long long ab = obs_data_get_int(daten, "ab");
	/* nach Löschungen und wenn ein Emote-Bild nachkommt */
	bool neu_zeichnen = emotes_uebernehmen(d, daten);
	std::vector<QString> neue;
	obs_data_array_t *liste = obs_data_get_array(daten, "liste");
	const size_t n = liste ? obs_data_array_count(liste) : 0;
	for (size_t i = 0; i < n; i++) {
		obs_data_t *e = obs_data_array_item(liste, i);
		auto feld = [e](const char *k) {
			return QString::fromUtf8(obs_data_get_string(e, k));
		};
		if (obs_data_get_int(e, "n") <= ab) {
			/* hat das Dock schon */
		} else if (feld("art") == "weg") {
			const QString p = feld("p"), id = feld("id"), nutzer = feld("nutzer");
			const bool alle = obs_data_get_bool(e, "alle");
			auto &z = d->chat_zeilen;
			const size_t vorher = z.size();
			z.erase(std::remove_if(z.begin(), z.end(),
					       [&](const ChatZeile &x) {
						       return x.plattform == p &&
							      (alle || (!id.isEmpty() && x.id == id) ||
							       (!nutzer.isEmpty() && x.nutzer == nutzer));
					       }),
				z.end());
			neu_zeichnen = neu_zeichnen || z.size() != vorher;
		} else {
			d->chat_zeilen.push_back({feld("p"), feld("id"), feld("nutzer"), chat_html(d, e)});
			neue.push_back(d->chat_zeilen.back().html);
		}
		obs_data_release(e);
	}
	obs_data_array_release(liste);
	while (d->chat_zeilen.size() > CHAT_MAX)
		d->chat_zeilen.pop_front();
	if (neu_zeichnen) {
		chat_zeichnen(d);
		return;
	}
	for (const auto &html : neue)
		d->chat->append(mit_emotes(d, html));
}

void chat_senden(Dock *d)
{
	const QByteArray text = d->chatText->text().trimmed().toUtf8();
	if (text.isEmpty())
		return;
	const QByteArray ziel = d->chatZiel->currentData().toString().toUtf8();
	if (!sb_ms_chat_senden(ziel.constData(), text.constData())) {
		d->chatStand->setText(TXT("<span style='color:#ff5c5c'>Nicht gesendet: obs-websocket fehlt.</span>",
					  "<span style='color:#ff5c5c'>Not sent: obs-websocket is missing.</span>"));
		return;
	}
	d->chatText->clear();
	d->chat_folgen = true;
	d->chat->verticalScrollBar()->setValue(d->chat->verticalScrollBar()->maximum());
}

/* Ohne Meldung vom Server ginge Geschriebenes verloren, darum das Feld dann sperren */
void chat_verbindung_pruefen(Dock *d)
{
	if (d->chat_zeit && os_gettime_ns() - d->chat_zeit < 20000000000ULL)
		return;
	d->chat_zeit = 0;
	d->chat_kanaele = "-";
	d->chatText->setEnabled(false);
	d->chatKnopf->setEnabled(false);
	d->chatStand->setText(TXT("Keine Meldung vom Simulat-Streamer. Ist OBS dort verbunden (Übersicht → OBS) "
				  "und der Server aktuell?",
				  "No report from Simulat-Streamer. Is OBS connected there (Overview → OBS) and the "
				  "server up to date?"));
}

QWidget *chat_reiter(Dock *d)
{
	auto *seite = new QWidget();
	auto *lay = new QVBoxLayout(seite);
	d->chatStand = new QLabel(seite);
	d->chatStand->setTextFormat(Qt::RichText);
	d->chatStand->setWordWrap(true);
	d->chat = new QTextEdit(seite);
	d->chat->setReadOnly(true);
	d->chat->setUndoRedoEnabled(false);
	d->chat->setPlaceholderText(TXT("Noch keine Nachrichten", "No messages yet"));
	d->chat->document()->setMaximumBlockCount((int)CHAT_MAX);
	QScrollBar *rolle = d->chat->verticalScrollBar();
	QObject::connect(rolle, &QScrollBar::valueChanged, seite,
			 [d, rolle](int wert) { d->chat_folgen = wert >= rolle->maximum() - 4; });
	QObject::connect(rolle, &QScrollBar::rangeChanged, seite, [d, rolle](int, int max) {
		if (d->chat_folgen)
			rolle->setValue(max);
	});
	auto *zeile = new QHBoxLayout();
	d->chatZiel = new QComboBox(seite);
	d->chatZiel->setToolTip(TXT("Wohin die Nachricht geht", "Where the message goes"));
	d->chatZiel->setVisible(false);
	d->chatText = new QLineEdit(seite);
	d->chatText->setMaxLength(500);
	d->chatText->setPlaceholderText(TXT("Nachricht schreiben …", "Write a message …"));
	d->chatKnopf = new QPushButton(TXT("Senden", "Send"), seite);
	QObject::connect(d->chatText, &QLineEdit::returnPressed, seite, [d]() { chat_senden(d); });
	QObject::connect(d->chatKnopf, &QPushButton::clicked, seite, [d]() { chat_senden(d); });
	zeile->addWidget(d->chatZiel);
	zeile->addWidget(d->chatText, 1);
	zeile->addWidget(d->chatKnopf);
	lay->addWidget(d->chatStand);
	lay->addWidget(d->chat, 1);
	lay->addLayout(zeile);
	chat_dock = d;
	return seite;
}

/* ---------- Checkliste vor dem Livegehen ---------- */

struct Punkt {
	QString id, text, hinweis;
	bool ok;
};
struct Check {
	bool an = false;
	std::vector<Punkt> punkte, automatisch;
	int offen() const
	{
		auto zaehlen = [](const std::vector<Punkt> &l) {
			return (int)std::count_if(l.begin(), l.end(), [](const Punkt &p) { return !p.ok; });
		};
		return zaehlen(punkte) + zaehlen(automatisch);
	}
};

/* Eben gesetzte Haken gelten sofort, die nächste Meldung vom Server kommt erst nach bis zu 2 s */
struct Haken {
	bool ok;
	uint64_t zeit;
};
std::map<QString, Haken> eben_gesetzt;

Check check_lesen(obs_data_t *meldung)
{
	Check c;
	obs_data_t *d = meldung ? obs_data_get_obj(meldung, "startcheck") : nullptr;
	if (!d)
		return c;
	c.an = obs_data_get_bool(d, "an");
	auto liste = [d](const char *name) {
		std::vector<Punkt> l;
		obs_data_array_t *a = obs_data_get_array(d, name);
		const size_t n = a ? obs_data_array_count(a) : 0;
		for (size_t i = 0; i < n; i++) {
			obs_data_t *x = obs_data_array_item(a, i);
			l.push_back({QString::fromUtf8(obs_data_get_string(x, "id")),
				     QString::fromUtf8(obs_data_get_string(x, "anzeige")),
				     QString::fromUtf8(obs_data_get_string(x, "hinweis")), obs_data_get_bool(x, "ok")});
			obs_data_release(x);
		}
		obs_data_array_release(a);
		return l;
	};
	c.punkte = liste("punkte");
	c.automatisch = liste("automatisch");
	obs_data_release(d);
	for (Punkt &p : c.punkte) {
		auto h = eben_gesetzt.find(p.id);
		if (h != eben_gesetzt.end() && os_gettime_ns() - h->second.zeit < 5000000000ULL)
			p.ok = h->second.ok;
	}
	return c;
}

Check check_stand()
{
	obs_data_t *m = server_meldung();
	Check c = check_lesen(m);
	obs_data_release(m);
	return c;
}

QString check_html(const std::vector<Punkt> &liste)
{
	QString html = "<table cellspacing='0' cellpadding='2'>";
	for (const Punkt &p : liste) {
		html += QString("<tr><td style='color:%1'><b>%2</b></td><td>%3")
				.arg(p.ok ? "#2ecc71" : "#ff5c5c", p.ok ? "✓" : "✗", p.text.toHtmlEscaped());
		if (!p.hinweis.isEmpty())
			html += QString("<br><span style='color:#8d93a5'>%1</span>").arg(p.hinweis.toHtmlEscaped());
		html += "</td></tr>";
	}
	return html + "</table>";
}

void check_fenster()
{
	static QPointer<QDialog> offen;
	if (offen) {
		offen->raise();
		offen->activateWindow();
		return;
	}
	const Check c = check_stand();
	auto *dlg = new QDialog(static_cast<QWidget *>(obs_frontend_get_main_window()));
	offen = dlg;
	dlg->setAttribute(Qt::WA_DeleteOnClose);
	dlg->setWindowTitle(TXT("Simulat-Streamer – Checkliste", "Simulat-Streamer – Checklist"));
	dlg->setMinimumWidth(420);
	auto *lay = new QVBoxLayout(dlg);
	lay->addWidget(new QLabel(TXT("<b style='font-size:16px'>Bereit für den Stream?</b>",
				      "<b style='font-size:16px'>Ready for the stream?</b>"),
				  dlg));
	lay->addWidget(new QLabel(TXT("<b>Das prüft der Server</b>", "<b>Checked by the server</b>"), dlg));
	auto *automatisch = new QLabel(dlg);
	automatisch->setTextFormat(Qt::RichText);
	automatisch->setWordWrap(true);
	lay->addWidget(automatisch);
	auto *los = new QPushButton(dlg);
	auto zeigen = [automatisch, los]() {
		const Check stand = check_stand();
		/* Meldet sich der Server gerade nicht, bleibt der letzte Stand stehen */
		if (!stand.an)
			return;
		automatisch->setText(check_html(stand.automatisch));
		const int n = stand.offen();
		los->setText(n ? QString(TXT("Trotzdem starten (%1 offen)", "Start anyway (%1 open)")).arg(n)
			       : QString(TXT("▶  Multistream starten", "▶  Start multistream")));
		los->setStyleSheet(
			n ? "QPushButton { padding:6px 14px; }"
			  : "QPushButton { background:#00bcd4; color:#001; font-weight:bold; padding:6px 14px; }");
	};
	if (!c.punkte.empty()) {
		lay->addWidget(new QLabel(TXT("<b>Zum Abhaken</b>", "<b>To tick off</b>"), dlg));
		auto *inhalt = new QWidget(dlg);
		auto *il = new QVBoxLayout(inhalt);
		il->setContentsMargins(0, 0, 0, 0);
		for (const Punkt &p : c.punkte) {
			/* „&“ wäre sonst ein Tastenkürzel */
			auto *cb = new QCheckBox(QString(p.text).replace("&", "&&"), inhalt);
			cb->setChecked(p.ok);
			QObject::connect(cb, &QCheckBox::toggled, dlg, [id = p.id, zeigen](bool an) {
				eben_gesetzt[id] = {an, os_gettime_ns()};
				sb_ms_haken_senden(id.toUtf8().constData(), an);
				zeigen();
			});
			il->addWidget(cb);
		}
		il->addStretch(1);
		auto *rolle = new QScrollArea(dlg);
		rolle->setWidgetResizable(true);
		rolle->setFrameShape(QFrame::NoFrame);
		rolle->setWidget(inhalt);
		rolle->setMinimumHeight(std::min(320, inhalt->sizeHint().height() + 4));
		lay->addWidget(rolle, 1);
	}
	auto *hinweis = new QLabel(TXT("Die Liste änderst du in der Weboberfläche unter Multistream → Checkliste.",
				       "You change the list in the web interface under Multistream → Checklist."),
				   dlg);
	hinweis->setWordWrap(true);
	hinweis->setStyleSheet("color:#8d93a5");
	lay->addWidget(hinweis);
	auto *zu = new QPushButton(TXT("Schließen", "Close"), dlg);
	/* Enter soll nie aus Versehen live gehen */
	los->setAutoDefault(false);
	zu->setDefault(true);
	auto *knoepfe = new QHBoxLayout();
	knoepfe->addStretch(1);
	knoepfe->addWidget(zu);
	knoepfe->addWidget(los);
	lay->addLayout(knoepfe);
	QObject::connect(zu, &QPushButton::clicked, dlg, &QDialog::close);
	QObject::connect(los, &QPushButton::clicked, dlg, [dlg]() {
		dlg->close();
		if (!sb_ms_aktiv())
			sb_ms_starten(false);
	});
	auto *timer = new QTimer(dlg);
	QObject::connect(timer, &QTimer::timeout, dlg, [dlg, zeigen]() {
		/* inzwischen woanders gestartet (nicht nur im Test) */
		if (sb_ms_aktiv() && !sb_ms_test())
			dlg->close();
		else
			zeigen();
	});
	timer->start(1000);
	zeigen();
	dlg->show();
	dlg->raise();
}

void aktualisieren(Dock *d)
{
	chat_verbindung_pruefen(d);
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
	const Check check = check_lesen(meldung);
	d->checkKnopf->setVisible(check.an && !an);
	d->checkKnopf->setText(check.offen()
				       ? QString(TXT("Checkliste: %1 offen", "Checklist: %1 open")).arg(check.offen())
				       : QString(TXT("Checkliste ✓", "Checklist ✓")));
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

extern "C" void sb_dock_starten(void)
{
	const Check c = check_stand();
	if (c.an && c.offen())
		check_fenster();
	else
		sb_ms_starten(false);
}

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
	d->checkKnopf = new QPushButton(d->w);
	d->checkKnopf->setToolTip(TXT("Was vor dem Livegehen noch zu tun ist", "What is left to do before going live"));
	d->checkKnopf->setVisible(false);
	QObject::connect(d->checkKnopf, &QPushButton::clicked, d->w, []() { check_fenster(); });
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
	d->raidJetzt = new QPushButton(TXT("Jetzt raiden …", "Raid now …"), d->w);
	d->raidJetzt->setToolTip(TXT("Öffnet deinen Twitch-Chat im Browser. Dort auf „Jetzt raiden“ klicken.",
				     "Opens your Twitch chat in the browser. Click “Raid now” there."));
	d->raidJetzt->setVisible(false);
	QObject::connect(d->raidJetzt, &QPushButton::clicked, d->w, [d]() { twitch_chat_oeffnen(d->kanal); });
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
	lay->addWidget(d->checkKnopf);
	lay->addWidget(d->testKnopf);
	lay->addWidget(d->test);
	lay->addWidget(d->fehler);
	lay->addWidget(d->ende);
	lay->addWidget(d->raidJetzt);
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
			sb_dock_starten();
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
	auto *emoteTimer = new QTimer(d->w);
	QObject::connect(emoteTimer, &QTimer::timeout, d->w, [d]() { emotes_bewegen(d); });
	emoteTimer->start(50);
	QObject::connect(d->w, &QObject::destroyed, [d]() {
		chat_dock = nullptr;
		delete d;
	});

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
	auto *chatAn = new QCheckBox(TXT("Chat-Reiter anzeigen", "Show the chat tab"), einst);
	chatAn->setToolTip(TXT("Zeigt den Chat von Twitch, YouTube und Kick als eigenen Reiter in diesem Dock.",
			       "Shows the chat of Twitch, YouTube and Kick as a separate tab in this dock."));
	chatAn->setChecked(sb_ms_mit_chat());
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
	el->addWidget(chatAn);
	el->addWidget(linie3);
	el->addWidget(vTitel);
	el->addWidget(vInfo);
	auto *ueber = new QLabel(
		TXT("Von Areadox · <a href='https://github.com/areadox/simulat-streamer/issues/new?template=fehler.yml'>Fehler melden</a> · "
		    "<a href='https://github.com/areadox/simulat-streamer/tree/main/obs-plugin'>Quellcode</a> (GPL-2.0)",
		    "By Areadox · <a href='https://github.com/areadox/simulat-streamer/issues/new?template=fehler.yml'>Report a bug</a> · "
		    "<a href='https://github.com/areadox/simulat-streamer/tree/main/obs-plugin'>Source code</a> (GPL-2.0)"),
		einst);
	ueber->setWordWrap(true);
	ueber->setOpenExternalLinks(true);
	el->addWidget(d->verteilung);
	el->addStretch(1);
	el->addWidget(ueber);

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
	const int chatNr = reiter->addTab(chat_reiter(d), "Chat");
	reiter->setTabVisible(chatNr, sb_ms_mit_chat());
	reiter->addTab(rollbar(einst), TXT("Einstellungen", "Settings"));
	QObject::connect(chatAn, &QCheckBox::toggled, reiter, [d, reiter, chatNr](bool an) {
		reiter->setTabVisible(chatNr, an);
		chat_leeren(d);
		sb_ms_mit_chat_setzen(an);
	});
	aktualisieren(d);
	if (!obs_frontend_add_dock_by_id("streambot_multistream", "Simulat-Streamer Multistream", reiter))
		blog(LOG_WARNING, "[streambot-multistream] Dock konnte nicht angelegt werden");
}

extern "C" void sb_dock_chat(const char *json)
{
	/* gerade ausgeschaltet: was noch unterwegs war, nicht mehr zeigen */
	if (!chat_dock || !sb_ms_mit_chat())
		return;
	obs_data_t *daten = obs_data_create_from_json(json ? json : "{}");
	if (!daten)
		return;
	chat_uebernehmen(chat_dock, daten);
	obs_data_release(daten);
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
	const QString kanal = d ? QString::fromUtf8(obs_data_get_string(d, "kanal")) : QString();
	const bool test = d && obs_data_get_bool(d, "test");
	obs_data_release(d);
	auto *hinweisLabel = new QLabel(hinweis, dlg);
	hinweisLabel->setWordWrap(true);
	hinweisLabel->setStyleSheet("color:#8d93a5");
	hinweisLabel->setVisible(!hinweis.isEmpty());
	auto *knoepfe = new QHBoxLayout();
	auto *raid = new QPushButton(TXT("Raid starten", "Start raid"), dlg);
	raid->setDefault(true);
	raid->setStyleSheet("QPushButton { background:#9146ff; color:white; font-weight:bold; padding:6px 14px; }");
	auto *sofort = new QPushButton(TXT("Sofort raiden", "Raid immediately"), dlg);
	sofort->setStyleSheet("QPushButton { background:#ff2a6d; color:white; font-weight:bold; padding:6px 14px; }");
	auto *sofortInfo = new QLabel(TXT("„Sofort raiden“ öffnet dazu deinen Twitch-Chat im Browser. "
					  "Klick dort auf „Jetzt raiden“, dann entfällt der Countdown.",
					  "“Raid immediately” also opens your Twitch chat in the browser. "
					  "Click “Raid now” there to skip the countdown."),
				      dlg);
	sofortInfo->setWordWrap(true);
	sofortInfo->setStyleSheet("color:#8d93a5");
	/* ältere Server schicken den Kanal nicht mit */
	sofort->setVisible(kanal_gueltig(kanal));
	sofortInfo->setVisible(kanal_gueltig(kanal));
	auto *keiner = new QPushButton(TXT("Kein Raid", "No raid"), dlg);
	knoepfe->addStretch(1);
	knoepfe->addWidget(keiner);
	knoepfe->addWidget(raid);
	knoepfe->addWidget(sofort);
	lay->addWidget(titel);
	lay->addWidget(liste);
	lay->addWidget(leer);
	lay->addWidget(eingabe);
	lay->addWidget(hinweisLabel);
	lay->addWidget(sofortInfo);
	lay->addLayout(knoepfe);
	if (n > 0)
		liste->setCurrentRow(0);

	/* Nach dem Start: Countdown bis Twitch raidet, „Jetzt raiden“ und Abbrechen */
	auto *laeuft = new QWidget(dlg);
	auto *ll = new QVBoxLayout(laeuft);
	ll->setContentsMargins(0, 0, 0, 0);
	auto *laeuftTitel = new QLabel(laeuft);
	laeuftTitel->setTextFormat(Qt::RichText);
	laeuftTitel->setWordWrap(true);
	auto *countdown = new QLabel(laeuft);
	countdown->setAlignment(Qt::AlignCenter);
	countdown->setStyleSheet("font-size:34px; font-weight:bold; color:#a970ff; padding:6px");
	auto *laeuftInfo = new QLabel(
		TXT("Twitch zählt bis zu 90 Sekunden herunter und raidet dann von selbst. Den Countdown "
		    "überspringt nur Twitchs Knopf „Jetzt raiden“: Er steht oben in deinem Twitch-Chat oder im Stream-Manager.",
		    "Twitch counts down for up to 90 seconds and then raids by itself. Only Twitch's “Raid now” "
		    "button skips the countdown: it is at the top of your Twitch chat or in the Stream Manager."),
		laeuft);
	laeuftInfo->setWordWrap(true);
	laeuftInfo->setStyleSheet("color:#8d93a5");
	auto *lk = new QHBoxLayout();
	auto *jetztChat = new QPushButton(TXT("Jetzt raiden: Twitch-Chat öffnen", "Raid now: open Twitch chat"), laeuft);
	jetztChat->setStyleSheet("QPushButton { background:#ff2a6d; color:white; font-weight:bold; padding:6px 14px; }");
	auto *jetztManager = new QPushButton(TXT("Stream-Manager öffnen", "Open Stream Manager"), laeuft);
	auto *abbrechen = new QPushButton(TXT("Raid abbrechen", "Cancel raid"), laeuft);
	auto *zurueck = new QPushButton(TXT("Zurück", "Back"), laeuft);
	auto *zu = new QPushButton(TXT("Schließen", "Close"), laeuft);
	lk->addWidget(jetztChat);
	lk->addWidget(jetztManager);
	lk->addStretch(1);
	lk->addWidget(abbrechen);
	lk->addWidget(zurueck);
	lk->addWidget(zu);
	ll->addWidget(laeuftTitel);
	ll->addWidget(countdown);
	ll->addWidget(laeuftInfo);
	ll->addLayout(lk);
	laeuft->setVisible(false);
	lay->addWidget(laeuft);

	struct Lauf {
		QString ziel;
		uint64_t start_ns = 0;
		bool raid_gesehen = false;
		bool fertig = false;
	};
	auto lauf = std::make_shared<Lauf>();
	const QList<QWidget *> auswahl = {titel, liste, leer, eingabe, hinweisLabel, sofortInfo, keiner, raid, sofort};
	const bool mitVorschlaegen = n > 0;
	const bool mitSofort = kanal_gueltig(kanal);
	const bool mitHinweis = !hinweis.isEmpty();
	auto eigenerKanal = [kanal]() { return kanal_gueltig(kanal) ? kanal : ende_stand.kanal; };
	auto auswahlZeigen = [=]() {
		lauf->fertig = true;
		laeuft->setVisible(false);
		for (QWidget *w : auswahl)
			w->setVisible(true);
		liste->setVisible(mitVorschlaegen);
		leer->setVisible(!mitVorschlaegen);
		hinweisLabel->setVisible(mitHinweis);
		sofort->setVisible(mitSofort);
		sofortInfo->setVisible(mitSofort);
		dlg->adjustSize();
	};
	auto anzeigen = [=]() {
		if (lauf->fertig)
			return;
		const QString ziel = lauf->ziel.toHtmlEscaped();
		const bool aktuell = ende_stand.zeit_ns > lauf->start_ns;
		const QString phase = aktuell ? ende_stand.phase : QString();
		const long long seit = (long long)((os_gettime_ns() - lauf->start_ns) / 1000000000ULL);
		if (phase == "raid")
			lauf->raid_gesehen = true;
		if (test) {
			laeuftTitel->setText(QString(TXT("<b>Test:</b> %1 gewählt, es wird nicht geraidet.",
							 "<b>Test:</b> %1 chosen, no raid is started.")).arg(ziel));
			countdown->setText("✓");
			lauf->fertig = true;
			QTimer::singleShot(4000, dlg, [dlg]() { dlg->close(); });
			return;
		}
		if (aktuell && lauf->raid_gesehen && phase != "raid") {
			laeuftTitel->setText(QString(TXT("<b>Raid zu %1 ist raus.</b>", "<b>Raid to %1 is out.</b>")).arg(ziel));
			countdown->setText("✓");
			lauf->fertig = true;
			QTimer::singleShot(4000, dlg, [dlg]() { dlg->close(); });
			return;
		}
		const bool fehlgeschlagen = ende_stand.meldung.contains("fehlgeschlagen") || ende_stand.meldung.contains("failed");
		if (aktuell && !lauf->raid_gesehen && phase == "abspann" && fehlgeschlagen) {
			/* Raid ging nicht los (z. B. Kanal offline): Grund zeigen, zurück zur Auswahl möglich */
			laeuftTitel->setText(QString("<b style='color:#ff5c5c'>%1</b>").arg(ende_stand.meldung.toHtmlEscaped()));
			countdown->setText("✗");
			zurueck->setVisible(true);
			abbrechen->setVisible(false);
			jetztChat->setVisible(false);
			jetztManager->setVisible(false);
			return;
		}
		long long rest = phase == "raid" && ende_stand.rest >= 0
					 ? ende_stand.rest - (long long)((os_gettime_ns() - ende_stand.zeit_ns) / 1000000000ULL)
					 : 90 - seit;
		rest = std::max(0LL, rest);
		laeuftTitel->setText(lauf->raid_gesehen ? QString(TXT("<b style='font-size:16px'>Raid zu %1 läuft</b>",
								       "<b style='font-size:16px'>Raid to %1 is running</b>")).arg(ziel)
							: QString(TXT("<b style='font-size:16px'>Raid zu %1 wird gestartet …</b>",
								      "<b style='font-size:16px'>Starting raid to %1 …</b>")).arg(ziel));
		countdown->setText(rest > 0 ? QString(TXT("noch %1 s", "%1 s left")).arg(rest)
					    : QString(TXT("Twitch raidet jetzt", "Twitch is raiding now")));
	};
	auto *uhr = new QTimer(dlg);
	QObject::connect(uhr, &QTimer::timeout, dlg, anzeigen);
	auto laeuftZeigen = [=](const QString &ziel) {
		lauf->ziel = ziel;
		lauf->start_ns = os_gettime_ns();
		lauf->raid_gesehen = false;
		lauf->fertig = false;
		for (QWidget *w : auswahl)
			w->setVisible(false);
		const bool k = kanal_gueltig(eigenerKanal());
		jetztChat->setVisible(k && !test);
		jetztManager->setVisible(k && !test);
		abbrechen->setVisible(!test);
		zurueck->setVisible(false);
		laeuftInfo->setVisible(!test);
		laeuft->setVisible(true);
		dlg->adjustSize();
		anzeigen();
		uhr->start(500);
	};
	QObject::connect(jetztChat, &QPushButton::clicked, dlg, [eigenerKanal]() { twitch_chat_oeffnen(eigenerKanal()); });
	QObject::connect(jetztManager, &QPushButton::clicked, dlg, [eigenerKanal]() { twitch_manager_oeffnen(eigenerKanal()); });
	QObject::connect(abbrechen, &QPushButton::clicked, dlg, [dlg]() {
		sb_ms_raid_senden("raidAbbrechen", "");
		dlg->close();
	});
	QObject::connect(zurueck, &QPushButton::clicked, dlg, [uhr, auswahlZeigen]() {
		uhr->stop();
		auswahlZeigen();
	});
	QObject::connect(zu, &QPushButton::clicked, dlg, [dlg]() { dlg->close(); });

	auto senden = [liste, eingabe, laeuftZeigen]() {
		QString ziel = eingabe->text().trimmed();
		if (ziel.isEmpty() && liste->currentItem())
			ziel = liste->currentItem()->data(Qt::UserRole).toString();
		if (ziel.isEmpty()) {
			eingabe->setFocus();
			return false;
		}
		sb_ms_raid_senden("raid", ziel.toUtf8().constData());
		const QString name = liste->currentItem() && eingabe->text().trimmed().isEmpty()
					     ? liste->currentItem()->text().section(" – ", 0, 0)
					     : ziel;
		laeuftZeigen(name);
		return true;
	};
	auto losschicken = [senden]() {
		senden();
	};
	QObject::connect(sofort, &QPushButton::clicked, dlg, [senden, kanal]() {
		if (senden())
			twitch_chat_oeffnen(kanal);
	});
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
