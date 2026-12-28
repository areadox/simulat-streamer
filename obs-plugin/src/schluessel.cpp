/*
Simulat-Streamer Multistream – die SRT-Adresse samt Passwort geheim vom Server empfangen.
obs-websocket läuft ohne TLS. Das Plugin nennt dem Server deshalb einen öffentlichen Schlüssel
(X25519), der Server schickt einen eigenen und die damit verschlüsselte Adresse. Gegenstück:
streambot-server/crates/sb-multistream/src/schluessel.rs
Copyright (C) 2026 areadox – GPL-2.0-or-later (siehe plugin-main.c)
*/

#include <QByteArray>
#include <QCryptographicHash>
#include <QRandomGenerator>
#include <cstdint>

extern "C" {
#include "intern.h"
#include "monocypher/monocypher.h"
}

namespace {

constexpr int SCHLUESSEL = 32, NONCE = 24, PRUEFSUMME = 16;

struct Paar {
	uint8_t geheim[SCHLUESSEL];
	QByteArray oeffentlich;
	Paar() : oeffentlich(SCHLUESSEL, 0)
	{
		quint32 zufall[SCHLUESSEL / 4];
		QRandomGenerator::system()->fillRange(zufall);
		memcpy(geheim, zufall, sizeof(geheim));
		crypto_wipe(zufall, sizeof(zufall));
		crypto_x25519_public_key(reinterpret_cast<uint8_t *>(oeffentlich.data()), geheim);
	}
};

/* Gilt, solange OBS läuft */
const Paar &paar()
{
	static const Paar p;
	return p;
}

const uint8_t *roh(const QByteArray &a)
{
	return reinterpret_cast<const uint8_t *>(a.constData());
}

} // namespace

void schluessel_nennen(obs_data_t *res)
{
	obs_data_set_string(res, "schluessel", paar().oeffentlich.toHex().constData());
}

char *schluessel_oeffnen(obs_data_t *geheim)
{
	const QByteArray server = QByteArray::fromHex(obs_data_get_string(geheim, "schluessel"));
	const QByteArray nonce = QByteArray::fromHex(obs_data_get_string(geheim, "nonce"));
	const QByteArray daten = QByteArray::fromHex(obs_data_get_string(geheim, "daten"));
	if (server.size() != SCHLUESSEL || nonce.size() != NONCE || daten.size() <= PRUEFSUMME)
		return nullptr;

	uint8_t gemeinsam[SCHLUESSEL];
	crypto_x25519(gemeinsam, paar().geheim, roh(server));
	QByteArray masse("simulat-streamer-plugin-1");
	masse.append(reinterpret_cast<const char *>(gemeinsam), SCHLUESSEL);
	masse += server;
	masse += paar().oeffentlich;
	QByteArray schluessel = QCryptographicHash::hash(masse, QCryptographicHash::Sha256);
	crypto_wipe(gemeinsam, sizeof(gemeinsam));
	crypto_wipe(masse.data(), (size_t)masse.size());

	const size_t laenge = (size_t)(daten.size() - PRUEFSUMME);
	char *text = static_cast<char *>(bzalloc(laenge + 1));
	const int falsch = crypto_aead_unlock(reinterpret_cast<uint8_t *>(text), roh(daten) + laenge, roh(schluessel),
					      roh(nonce), nullptr, 0, roh(daten), laenge);
	crypto_wipe(schluessel.data(), (size_t)schluessel.size());
	if (falsch) {
		bfree(text);
		return nullptr;
	}
	return text;
}
