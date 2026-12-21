/*
Streambot Multistream – Dock in OBS: Live-Zeit, Bitrate, Tonspuren, Zustand der Ziele
(meldet der Streambot-Server) und ein Start/Stopp-Knopf.

Copyright (C) 2026 areadox – GPL-2.0-or-later (siehe plugin-main.c)
*/

#include <obs-module.h>
#include <obs-frontend-api.h>
#include <util/platform.h>

#include <QFrame>
#include <QLabel>
#include <QMessageBox>
#include <QPushButton>
#include <QString>
#include <QTimer>
#include <QVBoxLayout>
#include <QWidget>

#include "streambot.h"

namespace {

struct Dock {
	QWidget *w = nullptr;
	QLabel *kopf = nullptr;
	QLabel *info = nullptr;
	QPushButton *knopf = nullptr;
	QLabel *ziele = nullptr;
	QLabel *fehler = nullptr;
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
		return "verbindet …";
	if (z == "fehler")
		return "Fehler";
	if (z == "aus")
		return "aus";
	return "bereit";
}

QString ziele_html(bool *server_da)
{
	static char puffer[16384];
	uint64_t zeit = 0;
	sb_ms_server(puffer, sizeof(puffer), &zeit);
	*server_da = zeit && os_gettime_ns() - zeit < 10000000000ULL && puffer[0];
	if (!*server_da)
		return "<span style='color:#8d93a5'>Keine Meldung vom Streambot-Server. Ist OBS dort verbunden "
		       "(Übersicht → OBS) und Multistream eingeschaltet?</span>";
	obs_data_t *d = obs_data_create_from_json(puffer);
	if (!d)
		return QString();
	QString html;
	obs_data_array_t *liste = obs_data_get_array(d, "ziele");
	const size_t n = liste ? obs_data_array_count(liste) : 0;
	for (size_t i = 0; i < n; i++) {
		obs_data_t *z = obs_data_array_item(liste, i);
		const char *zst = obs_data_get_string(z, "zustand");
		const QString name = QString::fromUtf8(obs_data_get_string(z, "name")).toHtmlEscaped();
		const long long spur = obs_data_get_int(z, "tonspur");
		const long long vod = obs_data_get_int(z, "vodspur");
		html += QString("<div><b>%1</b> <span style='color:#8d93a5'>Spur %2%3</span> &nbsp; "
				"<span style='color:%4'><b>%5</b></span></div>")
				.arg(name)
				.arg(spur)
				.arg(vod ? QString(" · VOD %1").arg(vod) : QString())
				.arg(farbe(zst))
				.arg(zustand_text(zst));
		const char *f = obs_data_get_string(z, "fehler");
		if (f && *f && QString::fromUtf8(zst) != "live")
			html += QString("<div style='color:#ff5c5c; font-size:small'>%1</div>")
					.arg(QString::fromUtf8(f).toHtmlEscaped());
		obs_data_release(z);
	}
	if (!n)
		html = "<span style='color:#8d93a5'>Keine Ziele eingeschaltet.</span>";
	obs_data_array_release(liste);
	obs_data_release(d);
	return html;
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
		titel = "Verbindet neu …";
	} else if (an) {
		punkt = "#ff3b3b";
		titel = "LIVE";
	} else {
		punkt = "#8d93a5";
		titel = "Aus";
	}
	d->kopf->setText(QString("<span style='color:%1; font-size:20px'>●</span> "
				 "<span style='font-size:18px; font-weight:700'>%2</span> &nbsp; "
				 "<span style='font-size:18px'>%3</span>")
				 .arg(punkt, titel, an ? dauer(sb_ms_seit()) : QString()));

	const int spuren = sb_ms_spuren();
	QString info = QString("%1 Tonspur%2").arg(spuren).arg(spuren == 1 ? "" : "en");
	if (an)
		info = QString("%1 kbit/s · ").arg((int)d->kbps) + info;
	if (!sb_ms_eingestellt())
		info += " · noch nicht eingestellt (im Streambot-Tab Multistream speichern)";
	d->info->setText(info);

	bool server_da = false;
	d->ziele->setText(ziele_html(&server_da));

	char f[512];
	sb_ms_fehler(f, sizeof(f));
	d->fehler->setText(QString::fromUtf8(f));
	d->fehler->setVisible(f[0] != 0);

	if (an) {
		d->knopf->setText("■  Multistream stoppen");
		d->knopf->setStyleSheet("QPushButton { background:#c0392b; color:white; font-weight:bold; }");
	} else {
		d->knopf->setText("▶  Multistream starten");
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
	d->knopf = new QPushButton(d->w);
	d->knopf->setMinimumHeight(40);
	d->fehler = new QLabel(d->w);
	d->fehler->setWordWrap(true);
	d->fehler->setStyleSheet("color:#ff5c5c");
	d->fehler->setVisible(false);
	auto *linie = new QFrame(d->w);
	linie->setFrameShape(QFrame::HLine);
	auto *zieleTitel = new QLabel("<b>Ziele</b>", d->w);
	d->ziele = new QLabel(d->w);
	d->ziele->setTextFormat(Qt::RichText);
	d->ziele->setWordWrap(true);

	lay->addWidget(d->kopf);
	lay->addWidget(d->info);
	lay->addWidget(d->knopf);
	lay->addWidget(d->fehler);
	lay->addWidget(linie);
	lay->addWidget(zieleTitel);
	lay->addWidget(d->ziele);
	lay->addStretch(1);

	QObject::connect(d->knopf, &QPushButton::clicked, d->w, [d]() {
		if (sb_ms_aktiv()) {
			if (QMessageBox::question(d->w, "Streambot Multistream", "Multistream wirklich stoppen?") !=
			    QMessageBox::Yes)
				return;
			sb_ms_stoppen();
		} else {
			sb_ms_starten();
		}
		aktualisieren(d);
	});

	auto *timer = new QTimer(d->w);
	QObject::connect(timer, &QTimer::timeout, d->w, [d]() { aktualisieren(d); });
	timer->start(1000);
	QObject::connect(d->w, &QObject::destroyed, [d]() { delete d; });
	aktualisieren(d);

	if (!obs_frontend_add_dock_by_id("streambot_multistream", "Streambot Multistream", d->w))
		blog(LOG_WARNING, "[streambot-multistream] Dock konnte nicht angelegt werden");
}
