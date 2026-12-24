// Action „Subathon Bus“ für das Subathon-Overlay.
// JavaScript-Fassung von SubathonBus.cs aus dem Subathon-Tool.
// Overlay und Dock rufen diese Action per WebSocket auf (DoAction) und übergeben „payload“
// (JSON-Text). Die Action schickt es an alle verbundenen Overlays weiter.
// Copyright (C) 2026 areadox – AGPL-3.0-or-later

function execute() {
  const payload = args.payload == null ? '' : String(args.payload);
  if (!payload.trim()) return false;
  CPH.WebsocketBroadcastJson(payload);
  return true;
}
