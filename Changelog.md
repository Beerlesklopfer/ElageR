# Changelog

Alle relevanten Änderungen an ElageR. Jeder Pull Request ergänzt hier einen Eintrag (neueste oben).

## [Unreleased]

### 2026-12-11 – Anmeldung: Bremse je Konto, Server-Proben nur mit `benutzer` (PR `feat/anmeldung-bremse`)

- **Bremse je Konto (a·xⁿ):** Neben den Grenzen je Adresse bremst jetzt jeder Benutzername für sich, über alle Adressen zusammen. Nach 3 Fehlversuchen wartet der nächste Versuch 1 s, dann 2, 4, 8 … Sekunden nach dem letzten, höchstens 15 Minuten. Ein Versuch in der Wartezeit bekommt 429 mit der Restzeit, auch mit richtigem Kennwort. Eine gelungene Anmeldung beendet die Bremse, nach 24 Stunden ohne Versuch ist sie vergessen. Prüfung der Grenzen und Zählen des Versuchs geschehen jetzt in einem Schritt (gleichzeitige Anfragen schlüpfen nicht mehr durch).
- **Server-Proben brauchen `benutzer`:** KI-Verbindungstest, Modellabfrage und Bildtest, Druckerstatus und Druckersuche, die Prüfung eines nicht eingerichteten Druckers sowie Anschluss und Adresse eines Druckers ändern. Mit all dem kann der Server eine frei gewählte Adresse ansprechen; mit nur `einstellungen` gibt es 403. Drucker und Etikettenmedien sonst bearbeiten bleibt bei `einstellungen`.
- README angepasst. Tests: Wartezeiten 1, 2, 4 …, höchstens 15 Minuten, ohne Überlauf; Bremse über mehrere Adressen, auch mit richtigem Kennwort, andere Namen unberührt, nach der Wartezeit kommt der Besitzer hinein und die Bremse endet; Rechte der Proben-Routen.
- Nach dem Review:
  - **Besitzer wird nicht ausgesperrt:** Von einer Adresse, von der sich das Konto in den letzten 30 Tagen angemeldet hat, wird nicht gebremst. Bisher konnte jemand mit wenigen Fehlversuchen alle 15 Minuten ein Konto dauerhaft bremsen, auch für den Besitzer.
  - Die Bremse hängt am Benutzer (ID), nicht an der Schreibweise des Namens: Akzent- oder Großschreibungsvarianten, die die Datenbank als denselben Namen nimmt, umgehen sie nicht mehr. Unbekannte Namen werden klein geschrieben gezählt.
  - Gezählt wird nur ein falsches Kennwort; ein abgewiesener Versuch (Wartezeit, volle Warteschlange) nicht. Abgewiesene Versuche zählen aber gegen die Grenze je Adresse, Abfragen der Wartezeit sind so begrenzt.
  - Höchstens 10.000 Einträge, alte Einträge werden höchstens einmal je Minute aufgeräumt (kein Durchlauf bei jeder Anmeldung).
  - Die Prüfung des eigenen Kennworts beim Ändern wird nicht gebremst.
  - **Drucker mit `einstellungen`:** Wer einen eingerichteten Drucker bearbeitet, schickt Anschluss und Adresse unverändert mit; das braucht kein `benutzer` mehr. Nur eine neue oder geänderte Adresse braucht `benutzer`. Der Status eines eingerichteten Druckers geht mit `einstellungen`, eine freie Adresse braucht `benutzer`.
  - Tests ohne Zeitabhängigkeit (Zeitpunkt des letzten Fehlversuchs wird gesetzt); Test der Druckerrechte mit nur `einstellungen`.
