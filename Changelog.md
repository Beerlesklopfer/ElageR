# Changelog

Alle relevanten Änderungen an ElageR. Jeder Pull Request ergänzt hier einen Eintrag (neueste oben).

## [Unreleased]

### 2026-12-11 – Druckdialog merkt sich Einstellungen und Fachauswahl (PR `feat/druckdialog-merken`)

- **Einstellungen je Etikettenart:** Der Druckdialog (Kanban-Karte, Kistenetikett, Inhaltsliste, Fachetiketten, Projektetikett) merkt sich im Browser (localStorage, Schlüssel `elager.print.v1.<art>`) Drucker, Medium, Rahmen/Umriss, Kopien, Schnitt, Ausrichtung, Feld- und Etikettengröße und „Merken“. Beim nächsten Öffnen derselben Art sind sie vorgewählt. Ein am Etikett gespeicherter Drucker bzw. ein gespeichertes Medium geht weiterhin vor. Gespeichert wird erst, wenn man etwas ändert, Texte (Bauteil, Kiste, Beschriftung) werden nie gemerkt.
- **Stille Rückfallebene:** Gibt es den gemerkten Drucker nicht mehr (oder ist er inaktiv), gilt wieder der für die Art vorgesehene Drucker. Das gemerkte Medium wird nur für den Drucker übernommen, für den es gewählt wurde, und nur, wenn es noch existiert und zur Druckerart (Etikettendrucker/Bürodrucker) passt. Ungültige Werte werden ohne Meldung durch die Vorgaben ersetzt.
- **Fachauswahl je Kiste:** Bei den Fachetiketten merkt sich der Dialog die angehakten Fächer je Kiste (`elager.print.v1.fach.kiste.<id>`). Beim Öffnen wird die Auswahl wiederhergestellt, gefiltert auf Fächer, die es noch gibt. Ohne gemerkte Auswahl gilt die Vorgabe aus PR #79 (nur belegte oder beschriftete Fächer, sonst der Hinweis). Der Nachdruck eines einzelnen Fachs ändert die gemerkte Auswahl nicht.
- **„Zurücksetzen“:** Ein kleiner Link im Dialog vergisst die gemerkten Einstellungen der Art (und die Fachauswahl der Kiste) und stellt die Vorgaben wieder her. Neue Texte in allen fünf Sprachen.

### 2026-12-11 – KI-Chat: Modelle ohne Bildeingabe (PR `feat/ki-ohne-bild`)

- Kann das Chat-Modell keine Bilder lesen (z. B. `qwen/qwen4-35b-a3b`), scheitert die Frage mit „Kamerabild mitsenden“ nicht mehr an „HTTP 400: Model does not support image input“. Das Kamerabild geht der Reihe nach an: das Chat-Modell, wenn es Bilder liest; sonst ein eigenes Bildmodell des Servers; sonst liest ein OCR-Modell den Aufdruck und das Chat-Modell bekommt diesen Text; sonst gehen nur die mit rxing erkannten Codes als Text mit. Im Chat steht, was passiert ist, z. B. „Dieses Modell kann keine Bilder lesen – Frage ohne Bild gesendet (erkannte Codes: …)“ bzw. „Aufdruck (OCR): …“. Fehler des OCR-Modells werden gemeldet, die Frage geht dann mit den Codes weiter.
- Lehnt ein Server ein Bild ab, fragt ElageR einmal ohne Bild nach und merkt sich das für dieses Modell 30 Minuten lang. Fähigkeiten werden außerdem beim Server erfragt (LM Studio `/api/v0/models`, Ollama `/api/show`; kurzer Timeout, Fehler werden übergangen).
- KI-Einstellungen: jeder Server hat jetzt eine Modellliste (anlegen, bearbeiten, löschen mit eigener Rückfrage) mit Modell-ID (Auswahl aus der Abfrage mit „– Bild“/„– nur Text“ oder frei), Anzeigename, Fähigkeiten Text/Bild/OCR (automatisch oder von Hand) und Rollen Chat/Bild/OCR/Suche (je Rolle ein Modell). „Bildeingabe testen“ schickt nur auf Knopfdruck ein winziges Testbild. Kann das Chat-Modell keine Bilder, erscheint eine Warnung mit den Bild- und OCR-Modellen des Servers als Vorschlag.
- Gespeichert als nummerierte Schlüssel im Abschnitt `[KI <Name>]`: `Modell<N>`, `Modell<N>.Name`, `Modell<N>.Kann` (`text,bild,ocr`; fehlt = automatisch), `Modell<N>.Rollen` (`chat,bild,ocr,suche`). Das alte `Modell=` bleibt lesbar (Chat-Modell) und wird beim Speichern auf das Chat-Modell gehalten.
- Server lassen sich jetzt umbenennen (Schlüssel und Modelle ziehen mit, der Standard-Server folgt); oben steht „KI-Chat verwendet: Server / Modell“. Ist die ElageR.ini schreibgeschützt, sagt ein Hinweis warum (Datei bzw. Ordner, Eigentümer, Rechte, Benutzer) und wie man es behebt; die Knöpfe bleiben sichtbar, aber gesperrt.
- Im Kopf des Chats lassen sich Server und Modell für die Sitzung wählen (nur im Browser gemerkt, ohne die Einstellungen zu ändern). Kann das gewählte Modell keine Bilder, sagt ein Hinweis unter „Kamerabild mitsenden“, was stattdessen gesendet wird.
- Nach dem Review:
  - Als „kann keine Bilder“ gilt nur noch eine passende Ablehnung mit HTTP 4xx (nicht 500) und engen Formulierungen; gemerkt wird das 30 Minuten lang.
  - Ein Server gilt erst als abgefragt, wenn er geantwortet hat; bei Ollama beendet ein unbekanntes Modell (404) die Abfrage der übrigen nicht mehr.
  - Codes aus Bildern im KI-Chat teilen sich die Begrenzung (zwei Bilder gleichzeitig) mit „Code lesen“; je Code höchstens 500 Zeichen.
  - Eine Frage endet spätestens nach 10 Minuten mit einer verständlichen Meldung; das OCR-Modell liest nur das erste Bild.
  - Neue Modelle bekommen eine Nummer hinter allen benutzten Schlüsseln (auch übrig gebliebenen wie `Modell7.Name`), und alle vier Schlüssel werden geschrieben.
  - KI-Server, die sich nur in Groß-/Kleinschreibung oder mehrfachen Leerzeichen unterscheiden, gelten beim Umbenennen und Speichern als derselbe; doppelte Leerzeichen im neuen Namen werden abgelehnt.

### 2026-12-11 – Fehler aus der Browser-Prüfung, Teil 1 (PR `fix/audit-teil1`)

- **Einbuchen mit Variantenwahl:** „Einbuchen“ im Kopf des Bauteil-Fensters buchte immer auf die erste Variante, ohne sie zu zeigen. Der Buchungsdialog hat jetzt eine Variantenauswahl, sobald das Bauteil mehr als eine Variante hat; ohne Wahl wird nicht gebucht („Bitte zuerst die Variante wählen …“). Mit nur einer Variante ist sie vorgewählt und wird genannt. „Einbuchen“ in einer Variantenzeile wählt diese Variante vor, sie lässt sich im Dialog noch ändern.
- **Lagerplatz vorgewählt:** Beim Einbuchen einer Variante steht nicht mehr „Ohne Kiste“ vor, sondern ihr vorhandener Lagerplatz (bei mehreren der mit dem größten Bestand). Die Auswahl „Lagerplatz“ nennt je Platz Kiste, Fach und Bestand und bucht direkt auf diesen Eintrag; darunter stehen „Ohne Kiste“ und die Kisten für einen neuen Platz.
- **Ungültige Menge:** Eine Eingabe wie „abc“ oder 0 blockierte das Buchen still. Der Dialog zeigt jetzt eine Fehlermeldung; auch Fehler des Servers stehen im Dialog.
- **Bauteil-Fenster, Reiter Lager:** Die Schaltflächen einer Zeile verrutschen nicht mehr. „Entfernen“ steht immer da wie im Lager (PR #75) und ist bei Bestand oder Reservierung gesperrt, mit dem Hinweis „Nur leere Lagerplätze lassen sich entfernen …“.
- **Tabellenzellen mit Bild:** `td.withpic` war `display: flex` und damit keine Tabellenzelle mehr: Die Trennlinie saß mitten in der Zeile, die gelbe Markierung „unter Mindestbestand“ füllte die Zeile nicht. Die Zelle bleibt jetzt Tabellenzelle, Bild und Text liegen in einem inneren Flex-Block (Bauteil-Fenster, Bestellungen, Projekte; Lager und Adressen hatten das schon).
- **Fachetiketten:** Der Dialog wählt nur noch Fächer mit Inhalt oder Etikett vor, statt alle (auch leere) Fächer; leere bleiben in der Liste und lassen sich von Hand ankreuzen.
- **Offener Bestellwert:** zählt nur noch nicht eingegangene Positionen (Offen, Bestellt, Später) und bei einer Teillieferung den noch fehlenden Rest. Gelieferte, eingelagerte und stornierte Positionen zählen nicht mehr mit.
- **Kopf des Bauteil-Fensters:** Beschreibung und Datenblatt sehen aus wie Name und Info: ohne Rahmen, beim Überfahren ein Rahmen, beim Bearbeiten ein Kupferrahmen, kein weißer Hintergrund mehr. Die Bezeichnungen „Beschreibung“ und „Datenblatt“ stehen als Platzhalter im Feld (für Bildschirmleser als `aria-label`). Die Beschreibung wächst mit dem Text, leer ist sie eine Zeile. Der Knopf „…“ zur Dateiwahl bleibt unauffällig rechts. Im Namensfeld ist die Rechtschreibprüfung aus, Enter speichert.
- **Keine leere neue Variante:** „Neue Variante“ speichert nicht mehr ohne Bezeichnung und Artikelnummer; der Dialog sagt, was fehlt.
- Neue Texte in den fünf Sprachen.
- Nach dem Review:
  - „Neuer Lagerplatz“ bucht nicht mehr still auf einen vorhandenen Platz. Bei einer Kiste legt der Dialog den Platz zuerst an (`POST /api/stock/entries`, mit Fach-Feld) und bucht dann genau darauf; einen schon vorhandenen Platz meldet er als Fehler. „Ohne Kiste“ sendet `ohne_kiste: true`: Der Server nimmt dann nur den Platz der Variante ohne Kiste oder legt ihn an, statt mit „liegt an n Lagerplätzen“ abzubrechen. Ohne das Feld bleibt `book_stock` (MCP) wie bisher; dazu gibt es einen Rust-Test. Gibt es den Platz ohne Kiste schon, steht er nur unter den vorhandenen Plätzen.
  - Eine neue Variante gilt als nicht leer, sobald Bezeichnung, Gehäuse, Hersteller, Artikelnr., zweite Artikelnr. oder Barcode angegeben ist.
  - Enter im Namen sendet das Kopfformular ab (`requestSubmit`), damit der Browser die Pflichtfelder prüft.
  - Offener Bestellwert: Bei Offen, Bestellt, Später und Teillieferung wird ein schon eingelagerter Anteil abgezogen.
  - Fachetiketten: Ist in der Kiste kein Fach belegt oder beschriftet, nennt der Dialog das.
  - Das gesperrte „Entfernen“ ist `aria-disabled`, damit der Hinweis beim Überfahren sichtbar bleibt; ein Klick darauf bewirkt nichts.
  - Ohne `field-sizing` passt sich die Höhe der Beschreibung auch einer neuen Breite an (ResizeObserver).
  - Fehler im Buchungsdialog erscheinen nur noch im Dialog, nicht zusätzlich als Meldung am Rand.
  - `PathField`: `label` gilt auch für mehrzeilige Felder; das ungenutzte `inputClass` ist entfernt.

### 2026-12-11 – Kamera-Dialog: Chat an der Seite (PR `feat/kamera-chat-seite`)

- Der KI-Chat steht im Kamera-Fenster jetzt als eigene Spalte rechts neben Kamera und Bedienelementen, über die volle Fensterhöhe. Der Verlauf scrollt für sich, das Eingabefeld bleibt unten am Chat stehen; das Fenster selbst muss nicht mehr gescrollt werden.
- Das Kamera-Fenster ist breiter (bis 1400 px bzw. 96 % der Fensterbreite). Eine früher von Hand eingestellte Größe des Kamera-Fensters gilt dafür nicht mehr.
- Ist das Kamera-Fenster schmal (unter 860 px, auch wenn es von Hand schmal gezogen wird), stehen Kamera und Chat untereinander; der Chat behält mindestens 12 rem Höhe, Kamera und Chatverlauf scrollen für sich, das Chat-Eingabefeld bleibt sichtbar.
- Nach dem Review: Umschalten nach Fensterbreite statt Bildschirmbreite (Container-Query); Chat-Spalte darf schmaler werden, bei sehr niedrigem Fenster scrollt sie als Ganzes; die alte gespeicherte Fenstergröße (`elager.window.camera`) wird entfernt; das Chat-Eingabefeld ist während der KI-Antwort nur gesperrt (readonly) statt deaktiviert, damit Weitertippen nicht die Tastenkürzel 1/2/Leertaste auslöst; Klassenname der Rückfrage-Nachricht kollidiert nicht mehr mit dem Eingabeformular.

### 2026-12-11 – Direkt bearbeiten: Kiste und Fach-Inhalt im Lager, Varianten und Lieferanten im Bauteil-Fenster (PR `feat/kiste-inline`)

- **Kistenkopf wie im Bauteil-Fenster:** Name (groß), Lagerort, Nummer, Info und Notiz der gewählten Kiste lassen sich direkt im Kopf ändern: Text, beim Überfahren ein Rahmen, beim Bearbeiten ein Kupferrahmen. Sobald etwas geändert ist, erscheinen „Speichern“ und „Verwerfen“; Enter speichert. Gespeichert werden nur die geänderten Felder über `PUT /api/t/kiste/{id}` (wie der Dialog „Bearbeiten“). Größe, Raster und Kistenvorlage bleiben im Dialog.
- **Fach-Inhalt (Etikett) direkt ändern:** Die Inhaltsbezeichnung eines Lagerplatzes (`bauteilkiste.bezeichnung`) steht in der Tabelle unter der Fachnummer und im Fach-Fenster unter dem Bauteil als Eingabefeld; gespeichert mit demselben „Speichern“ über `PUT /api/stock/{id} {bezeichnung}`. Das Fach-Fenster zeigt „Speichern“ und „Verwerfen“ ebenfalls, solange etwas offen ist.
- **Bauteil-Fenster: Varianten und Lieferanten direkt bearbeiten:** In der Variantentabelle lassen sich Bezeichnung, Gehäuse, Info, Artikelnr., Bemerkung, Hersteller und Status direkt ändern, im Reiter „Lieferanten“ Bestellnr., Preis und VPE (der Shop-Link steht als ↗ daneben). Gespeichert wird mit demselben „Speichern“ wie der Kopf des Bauteils, je Zeile nur die geänderten Felder über `PUT /api/variants/{id}` bzw. `PUT /api/suppliers/{id}`; „Verwerfen“ nimmt alles zurück. Öffnet man den Dialog „Bearbeiten“ einer Zeile mit ungespeicherten Eingaben, zeigt und speichert er sie mit. Mindestmenge und Bestand bleiben bei Lagerplatz und Buchung. Gemeinsamer Baustein `lib/rowedits.svelte.js` (auch für die Fach-Inhalte im Lager), Feldstil `.ie` in `styles.css`.
- **Nichts geht still verloren:** Buchen, Umlagern, Inventur, Einlagern und Neuladen behalten ungespeicherte Eingaben, solange es den Lagerplatz noch gibt. Fällt eine Zeile mit offener Eingabe weg (umgelagert, entfernt, gelöscht), sagt ein Hinweis, dass ihre Eingabe verworfen ist. Der Dialog „Bearbeiten“ zeigt die ungespeicherten Kopffelder und speichert sie mit. Wer mit offenen Änderungen eine andere Kiste wählt, eine neue Kiste anlegt, die Seite wechselt oder zurückgeht, wird im eigenen Dialog gefragt (nie `confirm()`); beim Schließen des Browser-Tabs fragt der Browser. Wird die Kiste gelöscht, entfällt die Frage.
- **Mehrere Wächter:** Die Rückfrage-Wächter der Seiten liegen jetzt übereinander. Ein Bauteil-Fenster über dem Lager nimmt beim Schließen den Wächter des Lagers nicht mehr mit; beim Schließen fragt nur das Bauteil-Fenster selbst.
- Nach dem Review:
  - Keine doppelte Rückfrage mehr: Hat ein Wächter (z. B. das Bauteil-Fenster) schon zugestimmt und hält ein späterer (das Lager) an, wird der erste für dasselbe Ziel nicht noch einmal gefragt. „Verwerfen“ im eigenen Dialog geht über eine einmalige Freigabe des Routers (`leaveAnyway`) weiter, ohne erneut zu fragen.
  - Als gespeichert gilt der gesendete Wert, nicht was seitdem getippt wurde.
  - Gehäuse und Status zeigen auch unbekannte oder leere Werte (Ersatzeintrag); fehlende Auswahllisten werden nachgeladen.
  - Ältere Antworten beim Laden des Kisteninhalts werden verworfen, nur die neueste Anfrage zählt.
  - Pflichtname und „nicht negativ“ gelten nur für tatsächlich geänderte Felder: Altdaten (Kiste ohne Name, negativer Preis) blockieren das Speichern anderer Felder nicht.
  - Die Lagerseite behält ihre Überschrift `<h1>` für Bildschirmleser; die Felder der Varianten- und Lieferantenzeilen nennen in ihrem `aria-label` die Variante bzw. den Lieferanten.
  - Preise und Mengen erscheinen ohne Gleitkomma-Reste (0,30000000000000004 → 0,3).
- Formular-IDs je Instanz eindeutig (`$props.id()`); neue Texte in den fünf Sprachen.

### 2026-12-11 – Kistenvorlage: Hersteller (PR `feat/kistenvorlage-hersteller`)

- **Ein Hersteller, mehrere Lieferanten:** Eine Kistenvorlage hat jetzt genau einen Hersteller (Adresse) mit Produkttyp (Typbezeichnung des Herstellers) und Produkt-Link (Produktseite des Herstellers), dazu beliebig viele Lieferanten als Angebotsliste wie die Lieferantenangebote einer Bauteilvariante: Lieferant, Bestellnr., Preis je VPE, VPE und ein eigener Bestell-Link je Angebot.
- **Dialog „Kistenvorlage bearbeiten“, Abschnitt „Bezug“:** oben in einer Zeile Hersteller (Auswahl, nur Adressen mit dem Merkmal „Hersteller“, „+“ legt einen neuen an) | Produkttyp | Produkt-Link mit „Öffnen“. Darunter die Angebotstabelle, Zeilen direkt bearbeitbar (Lieferant nur aus Adressen mit dem Merkmal „Lieferant“, mit „+“), Link mit „Öffnen“, „✕“ entfernt eine Zeile, „Angebot hinzufügen“ fügt eine an. Gespeichert wird alles zusammen mit „Speichern“; „Abbrechen“ verwirft auch die Angebote.
- **Hersteller und Lieferant sind getrennt:** Ein geänderter Hersteller muss eine Adresse mit dem Merkmal „Hersteller“ sein, ein geänderter Lieferant (Angebot und altes Einzelfeld) eine mit dem Merkmal „Lieferant“ („… ist nicht als Lieferant gekennzeichnet“). Ein reiner Hersteller wie Lockweiler gilt also nicht als Lieferant. Unveränderte Einträge bleiben, auch wenn die Adresse inzwischen fehlt oder ihr Merkmal verloren hat. Links müssen mit `http://` oder `https://` beginnen.
- **Löschschutz:** Eine Adresse, die eine Kistenvorlage als Hersteller oder ein Kistenvorlagen-Angebot als Lieferant nennt, lässt sich nicht löschen. Wird eine Kistenvorlage gelöscht, gehen ihre Angebote mit.
- **Liste der Kistenvorlagen und Lager:** Die Spalte „Bezug“ zeigt Hersteller, Produkttyp, Produktseite und je Angebot Lieferant, Bestellnr., Preis und Shop-Link. Der Kopf einer Kiste nennt den Hersteller ihrer Vorlage; Lieferant, Bestellnr., Preis und Shop-Link dort kommen aus dem günstigsten Angebot (Preis je Stück, Angebote mit Lieferant zuerst).
- **DDL v12** (rein ergänzend): auf `elager_kistenart` die Spalten `Hersteller_ID` (INTEGER, verweist wie `Lieferant_ID` auf `adr.ID`) und `Hersteller_Url`; neue Tabelle `elager_kistenart_angebot` (ID, IDGUID, IDGUIDT, AendDatum, `Kistenart_ID` mit Fremdschlüssel ON DELETE CASCADE, `Lieferant_ID`, `Bestellnr`, `Url`, `Preis`, `VPE`, `Info`). Einmalige Übernahme der alten Einzelfelder beim Heben auf v12 (Merker `kistenart_angebot` in `elager_meta`): Ist ein Lieferant gesetzt, werden Bestellnr., Url und Preis sein erstes Angebot; ohne Lieferant wandert die Url nach `Hersteller_Url` (so bei Vorlage 4 mit dem Link zu lockweiler-werke.com), Bestellnr./Preis werden dann ein Angebot ohne Lieferant. Die alten Spalten `Lieferant_ID`, `Bestellnr`, `Url`, `Preis` bleiben für ältere Leser stehen, die Oberfläche nutzt sie nicht mehr.
- **REST:** `GET/POST /api/boxes/kinds/{id}/offers`, `PUT/DELETE /api/boxes/kinds/offers/{id}`; `GET /api/boxes/kinds` liefert je Vorlage `hersteller_id`, `hersteller`, `hersteller_url` und `angebote`, `GET /api/boxes` zusätzlich `bezug_hersteller` und `bezug_hersteller_url`.
- **MCP:** `list_box_kinds` liefert Hersteller (`hersteller_id`, `hersteller`, `hersteller_url`, `produkttyp`) und die Angebote mit; die Beschreibung nennt beides.
- Texte in den fünf Sprachen. Tests: Hersteller und Produkt-Link speichern und lesen, unbekannte Adresse, Hersteller als Lieferant und Lieferant als Hersteller abgewiesen, Löschschutz der Adressen; Angebote anlegen, auflisten, ändern, prüfen, löschen und mit der Vorlage entfernen (Domäne und REST-Handler); Übernahme der Einzelfelder mit und ohne Lieferant, nur einmal.

### 2026-12-11 – Lagertabelle: Knöpfe bleiben in der Spalte (PR `fix/storage-table`)

- **Gleiche Knopfreihe in jeder Zeile:** „Entfernen“ steht jetzt immer da, bei Lagerplätzen mit Bestand ausgegraut mit Hinweis („erst ausbuchen oder umlagern“). Vorher fehlte der Knopf dort, und +, −, Inventur und Umlagern rückten nach rechts.
- **Zahlenspalten:** Die Überschriften von Menge und Mindestmenge stehen rechtsbündig über den Zahlen (gilt für alle Tabellen).

### 2026-12-11 – KI-Chat einrichten: KI-Server in den Einstellungen, KI-Schnittstelle zieht in die Einstellungen (PR `feat/ki-einstellungen`)

- **Neuer Reiter „KI“ in den Einstellungen** mit zwei Teilen: „KI-Chat (lokale KI)“ und „KI-Schnittstelle (MCP)“. Der Menüpunkt „KI-Schnittstelle“ in der Seitenleiste entfällt; seine Seite steht unverändert im zweiten Teil. Alte Verweise auf `#/ai` (auch `ui_navigate` mit `ai`) führen dorthin (`#/settings?tab=ai&part=mcp`).
- **KI-Server einrichten:** Liste der Server für den KI-Chat im Kamera-Fenster mit Name, Adresse (OpenAI-kompatibel), Modell, API-Schlüssel und optionaler CA-Datei (mit Pfadauswahl). Server hinzufügen, ändern und löschen (Rückfrage im eigenen Dialog), Standard-Server wählen, Adresse der Websuche (SearXNG). Gespeichert wird über den bestehenden Schreiber der ElageR.ini als `[KI <Name>]`, `[KI] Standard` und `[KI] Suche`; andere Einträge und Kommentare in diesen Abschnitten bleiben. Ein gelöschter Server verliert alle seine Einträge, ein leerer Abschnittskopf wird entfernt. Der Name eines gespeicherten Servers bleibt fest.
- **Lokale KI auf Port 1234:** Für einen neuen Server steht `http://<host>:1234/v1` als Vorgabe im Adressfeld. Ein Rechnername ohne Port wird zu `http://<Rechner>:1234/v1` ergänzt, ein Rechner mit Port ohne Pfad bekommt `/v1`; eine Adresse mit Pfad bleibt, wie sie ist.
- **Modell aus der Liste des Servers:** Das Feld „Modell“ ist ein Kombifeld: freie Eingabe bleibt möglich, die Vorschläge kommen aus `GET <Url>/models`. Sie werden beim ersten Öffnen geladen oder mit dem Knopf „Modelle abfragen“ neu geholt, auch vor dem ersten Speichern mit der Adresse und dem Schlüssel aus dem Formular. Fehler stehen auf Deutsch unter dem Feld.
- **„Verbindung testen“** je gespeichertem Server: fragt `<Url>/models` mit Schlüssel und CA und meldet, ob das eingestellte Modell dabei ist, oder den Fehler.
- **API-Schlüssel nur schreibbar:** Die Einstellungen liefern nie den Schlüssel, nur „gesetzt: ja/nein“. Ein leeres Feld behält den gespeicherten Schlüssel (das prüft jetzt auch der Server, für alle geheimen Werte), „Schlüssel entfernen“ löscht ihn. Den gespeicherten Schlüssel schickt ElageR nur an die gespeicherte Adresse; wer eine andere Adresse abfragt, muss den Schlüssel neu eingeben. Ein im Formular getippter Schlüssel geht nur im Rumpf der Anfrage zum Server, nie in der URL. Die Adresse eines KI-Servers muss mit `http://` oder `https://` beginnen.
- **Kamera-Fenster:** Ohne eingerichteten KI-Server zeigt der KI-Chat einen kurzen Hinweis mit „KI-Chat einrichten“ (öffnet die Einstellungen an der richtigen Stelle) statt nichts.
- **API:** `POST /api/ai/test {name}` (Verbindungstest eines gespeicherten Servers) und `POST /api/ai/models {name?, url?, key?, ca?}` (Modell-Liste), beide nur lokal oder mit Token, Antwort `{ok, message, models}`.
- Alle neuen Texte in den fünf Sprachen; Tests für den Rundlauf der ElageR.ini (Schlüssel verdeckt, bei leerer Eingabe behalten, ausdrücklich entfernt, andere Einträge bleiben) und für Test und Modell-Liste ohne Netz (geschlossener Port und ein kleiner axum-Stummel auf 127.0.0.1).
- Nach dem Review:
  - Ändert sich bei einem KI-Server Schema, Rechner oder Port der Adresse, während der gespeicherte API-Schlüssel bleibt, lehnt der Server das Speichern ab („Adresse geändert: bitte den API-Schlüssel neu eingeben (oder entfernen)“). Das gilt im Reiter „KI“, im allgemeinen Editor der ElageR.ini und für jede Schreibweise. Ein neuer Abschnitt, der sich von einem vorhandenen nur in Groß-/Kleinschreibung unterscheidet (`[KI lokal]` neben `[KI Lokal]`), wird als Doppel abgewiesen. Der Reiter „KI“ zeigt den Hinweis schon beim Ändern der Adresse.
  - Gibt ein Server den Schlüssel in seiner Fehlermeldung zurück, erscheint er bei Verbindungstest, Modell-Liste und Chat als `***`.
  - Eine leere Eingabe behält nur echte Geheimnisse (Passwort, API-Schlüssel und Token aus dem Schema sowie `ApiKey` eines KI-Servers). Einträge, die nur nach Geheimnis klingen (z. B. `Hotkey`), lassen sich wieder leeren; angezeigt werden sie weiterhin nicht.
  - `[KI] Suche` muss auch auf dem Server mit `http://` oder `https://` beginnen.
  - Formular-IDs und Radiogruppe im Reiter „KI“ sind je Instanz eindeutig (`$props.id()`).
  - Beim Wechsel des Einstellungs-Reiters mit ungespeicherten Änderungen fragt der eigene Dialog statt `confirm()`.
  - Kann der KI-Chat die Server nicht laden, sagt er das (mit „Erneut versuchen“), statt „noch kein KI-Server“ zu melden.

### 2026-12-11 – Fokus-Werkzeuge zum Einsortieren: Codes lesen im Kamera-Fenster, Übersicht und Mikroskop (PR `feat/fokus-scan`)

- **Code lesen:** Das Kamera-Fenster liest Etiketten-Codes (QR, Data Matrix, PDF417, Code 128/39/93, EAN-13/UPC-A) der groß gezeigten Kamera, auf Knopfdruck („Jetzt lesen“, Leertaste) oder dauernd (etwa alle 0,7 s, nur wenn sich das Bild geändert hat, immer nur eine Anfrage zugleich). Ein neuer Treffer piept und blinkt kurz; derselbe Code meldet sich erst nach ein paar Sekunden wieder. Der Server liest die Codes selbst (rxing), auch mit gestrecktem Kontrast und verkleinert, und schaut nur lesend im Bestand nach.
- **Was ein Code bedeutet:** `EL-K<Kiste>` zeigt die Kiste mit „Kiste öffnen“. `EL-V<Variante>` zeigt Bauteil, Bestand und groß „zurück in Kiste X, Fach Y“, mit „Bestand zählen“ (Inventur für diesen Platz) und „Einlagern“. Lieferanten-Etiketten werden gelesen: DigiKey, Mouser und andere (Data Matrix nach ISO/IEC 15434: Bestellnummer, Herstellernummer, Menge, Auftrag, Los, Datumscode, Herkunftsland, Hersteller), LCSC (QR `{pc:…,pm:…,qty:…}`) und TME (QR `QTY:… PN:… MPN:…`); alles andere (z. B. die EAN einer Reichelt-Tüte) bleibt Text. Gesucht wird nach Bestellnummer (`bauteiladr.BestellNr`), Herstellernummer (`ArtikelNr`/`ArtikelNr2`, auch ohne Bindestriche und mit Verpackungs-Endung wie `E4`), Barcode/EAN und Bauteilname. Jeder Treffer zeigt seine Plätze mit „Einlagern“, vorausgefüllt mit Bauteil, Variante und der Menge vom Etikett; ohne Platz wählt man Kiste und Fach. Ohne Treffer zeigt das Fenster die gelesenen Daten mit „In KI-Chat fragen“ (setzt sie ins Eingabefeld des Chats) und „Bauteil anlegen …“ (öffnet „Neues Bauteil“ mit der Herstellernummer als Name). Angelegt oder gebucht wird nichts ohne den Benutzer.
- **Übersicht und Mikroskop:** Jede Kamera kann die Rolle „Übersicht“ oder „Mikroskop“ bekommen (im Browser nach dem Kameranamen gemerkt). Die Knöpfe bzw. die Tasten **1** und **2** schalten zwischen beiden um, ein Klick auf ein Vorschaubild zeigt diese Kamera groß. Das Mikroskop öffnet mit der höchsten Auflösung und mit „Aufdruck hervorheben“. Der KI-Chat schickt nur das Bild der groß gezeigten Kamera mit.
- **API:** `POST /api/scan` mit dem Bild als Body (PNG oder PGM, höchstens 16 MB; JPEG wird abgewiesen) liefert je Code Format, Text, Bedeutung, Kiste und Kandidaten mit Plätzen. `POST /api/scan/resolve` schlägt schon gelesene Codes erneut nach (nach dem Buchen). `#/parts?new=<Name>` öffnet „Neues Bauteil“ mit dem Namen.
- Technik: neue Abhängigkeit `rxing` (ZXing-Portierung, Apache-2.0) nur mit den nötigen Decodern, ohne Bild-Codecs; dazu kommen `num`, `regex`, `unicode-segmentation`, `codepage-437` und `rxing-one-d-proc-derive`.
- Nach dem Review: Höchstens zwei Bilder werden zugleich gelesen, und das gilt jetzt auch, wenn der Browser die Anfrage abbricht (der Lese-Thread hält seinen Platz bis zum Ende); je Bild werden höchstens 10 Codes nachgeschlagen. Ein Bild darf höchstens 4096 × 4096 Pixel haben; PNG wird Zeile für Zeile direkt in Grau gelesen, so belegt auch ein kleines PNG mit riesigen Maßen keinen großen Speicher mehr (PNG mit Zeilensprung wird abgewiesen). Das Kamera-Fenster schickt das Bild mit höchstens 1920 Pixeln an der langen Seite, beim Mikroskop mit 2400 Pixeln (so groß, wie der Server liest). Beim dauernden Lesen bleibt das Ergebnis ruhig: Es pausiert, solange Maus oder Fokus im Ergebnis sind oder eine Kisten-/Fachauswahl offen ist (die Statuszeile sagt das), ein unbekannter Code ohne Treffer verdrängt keine schon gefundenen Bauteile, und ein Strichcode (1D) zählt erst, wenn zwei Bilder nacheinander dasselbe lesen. Gescannter Text wirkt in der Suche nicht mehr als Platzhalter (`%`, `_` werden mit `ESCAPE` maskiert). Etiketten: Mengen nur aus Ziffern und höchstens 10 Mio.; `1V` ist nur der Hersteller, als Lieferant wird nur DigiKey sicher erkannt (Mouser und andere bleiben ohne Namen); `P` ohne `30P` ist die Kundennummer und wird angezeigt, aber nicht als Bestellnummer gesucht (außer DigiKeys eigene Nummer auf `-ND`); ohne `[)>`-Kopf braucht es mindestens drei Felder; bei TME bleibt ein Hersteller mit Leerzeichen („Texas Instruments“) ganz. Wie ein Treffer gefunden wurde, wird übersetzt angezeigt. PGM braucht ein Leerzeichen nach `P5`.
- **Lager:** Ein leerer Lagerplatz (0 Stück, nichts reserviert) hat im Fach-Fenster und in der Liste unter dem Raster einen Knopf „Entfernen“; nach einer Rückfrage im eigenen Dialog wird er über `DELETE /api/stock/{id}` gelöscht. Der Server lehnt ab, solange Bestand, eine Reservierung oder eine offene Bestellposition daran hängt; die Buchungen im Journal bleiben.

### 2026-12-11 – Datenblätter in der Datenbank (PR `feat/datenblaetter`)

- **Mehrere Datenblätter:** Ein Bauteil hat jetzt beliebig viele Datenblätter, im neuen Reiter „Datenblätter“ (mit Anzahl). Ein Eintrag gilt für das ganze Bauteil („alle Varianten“) oder für eine Variante. Er ist entweder eine hochgeladene Datei, die in der Datenbank liegt, oder ein Verweis (URL oder Pfad wie in EleLa). Öffnen, Herunterladen, Name und Info ändern, Löschen. Das bisherige EleLa-Feld „Datenblatt“ (Handbuch) und das Hochladen in den Handbuch-Ordner bleiben unverändert.
- **Sicher ausgeliefert:** Den Dateityp bestimmt der Server aus dem Inhalt, nicht aus der Angabe des Browsers. Im Browser angezeigt werden nur PDF, PNG, JPEG, GIF, WebP und reiner Text, alles andere kommt als Download. Immer mit `nosniff` und `Content-Security-Policy: sandbox`. Höchstens 64 MB je Datei. Dieselbe Datei zweimal beim selben Bauteil bzw. derselben Variante wird mit Hinweis abgelehnt.
- **Einlagern aus EleLa:** In den Einstellungen (Allgemein) kopiert „Handbuch-Dateien in die Datenbank einlagern“ die Dateien, die im EleLa-Feld „Datenblatt“ von Bauteilen und Varianten stehen, in die Datenbank. URLs werden Verweise. Pfade werden wie beim Öffnen aufgelöst (`($H)`, `($P)`, `($B)`, Pfad-Zuordnungen, nur innerhalb der Dokumentordner). Zuerst zeigt eine Prüfung, was eingelagert würde und was nicht geht (Datei fehlt, zu groß, nicht freigegeben). Erst danach wird eingelagert. Schon Eingelagertes wird übersprungen. Das EleLa-Feld bleibt, wie es ist.
- **Datenbank:** ElageR-Erweiterung v11, rein additiv. Neue Tabelle `elager_datenblatt` (Bauteil bzw. Variante mit ID und GUID, Bezeichnung, Dateiname, MIME-Typ, Größe, SHA-256, Daten als BLOB/BYTEA/LONGBLOB oder Url, Info). Trigger an `bauteil` und `bauteilvariante` entfernen die Datenblätter mit ihrem Besitzer, auch wenn EleLa löscht. Beim Zusammenführen von Bauteilen wandern die Datenblätter des Bauteils mit.
- **API:** `GET /api/parts/{id}/datasheets`, `POST /api/datasheets/file?part_id=|variant_id=&name=` (Datei als Body), `POST /api/datasheets/link`, `PUT`/`DELETE /api/datasheets/{id}`, `GET /api/datasheets/{id}/file` (auch mit dem Lese-Schlüssel `?token=`), `POST /api/datasheets/import` mit `dry_run` (nur lokal oder mit Token). Die Bauteil-Details enthalten `datenblaetter` (ohne Dateiinhalt).
- **MCP:** neues Werkzeug `list_datasheets` (nur lesend, auch für den KI-Chat). `get_part` liefert die Datenblätter mit.
- Nach dem Review:
  - Hochladen braucht weniger Speicher. Der Platz in der Warteschlange (höchstens zwei Uploads gleichzeitig) wird belegt, bevor die Datei gelesen wird. Die Datei wird nicht mehr mehrfach kopiert, auch nicht beim Schreiben in die Datenbank.
  - Herunterladen braucht weniger Speicher: Die Datei wird ohne Kopie gelesen und gestreamt, höchstens vier Downloads gleichzeitig. Ändern und Löschen lesen den Dateiinhalt nicht mehr mit.
  - Lädt man dieselbe Datei zweimal gleichzeitig zum selben Bauteil hoch, entsteht kein Doppel mehr: Der Besitzer wird beim Hinzufügen gesperrt.
  - PDFs werden ohne `Content-Security-Policy: sandbox` ausgeliefert, damit der PDF-Betrachter des Browsers (Chrome) sie öffnet. Alle anderen Dateien bleiben in der Sandbox.
  - Das Einlagern prüft ohne Angabe nur (`dry_run` ist Standard). Prüfen geht auch bei schreibgeschützter Datenbank, Einlagern nicht. Leere Dateien, FIFOs und Geräte werden gemeldet statt gelesen, und es wird nie mehr als die Obergrenze gelesen. Pfade außerhalb der Dokumentordner nennt die Meldung nicht mehr.
  - Die Datenblatt-Endpunkte verlangen die Erweiterung v11. PostgreSQL: Jede Tabelle hat ihre eigene Trigger-Funktion, und die Trigger werden nur angelegt, wo sie fehlen (kein erneutes Sperren der EleLa-Tabellen bei jedem Upgrade).

- **Kistenvorlage:** neues Textfeld „Produkttyp“ für die Typbezeichnung des Herstellers (z. B. bei Lockweiler), damit sich genau dieselbe Kiste nachbestellen lässt. Es steht in der Vorlagenliste und im Kistenkopf beim Bezug. Die Spalte `Produkttyp` kommt mit Erweiterung v11.

### 2026-12-11 – Wissen: visueller Editor (PR `feat/wiki-tinymce`)

- **Visuell oder Markdown:** Der Editor eines Wissenseintrags hat einen Umschalter „Visuell“ / „Markdown“. „Visuell“ (Vorgabe) ist ein WYSIWYG-Editor (TinyMCE), „Markdown“ das bisherige Textfeld mit Vorschau. Die Wahl merkt sich der Browser.
- **Gespeichert wird weiter Markdown:** `wissen.Beschreibung` bleibt lesbares Markdown, nie HTML, so sieht EleLa weiter reinen Text. Beim Öffnen wandelt der Server das Markdown um, jede Änderung wird kurz danach (und beim Verlassen des Editors) wieder zu Markdown: Überschriften mit `#`, Listen mit `-`, Tabellen mit `|`, `~~durchgestrichen~~`, Aufgabenlisten `- [ ]` / `- [x]`, Codeblöcke mit ```` ``` ````, einfache Zeilenumbrüche bleiben Zeilenumbrüche. Öffnen und Speichern ohne Änderung lässt den Text unverändert.
- **Wiki-Links:** `[[Seite]]`, `[[bauteil:548]]` und `[[Ziel|Beschriftung]]` bleiben beim Hin und Her erhalten. Der Knopf „[[ ]]“ fügt einen Wiki-Link ein (Ziel und Beschriftung in einem Dialog), ein Doppelklick auf einen Wiki-Link bearbeitet ihn. Im Editor ist ein Wiki-Link ein Stück: Man tippt nicht hinein, Ziel und Beschriftung ändert der Dialog. `[[…]]` lässt sich auch direkt tippen.
- **Werkzeugleiste:** nur, was Markdown kann: Absatz/Überschrift 1–3/Codeblock, fett, kursiv, durchgestrichen, Code, Aufzählung, nummerierte Liste, Aufgabenliste, Link, Wiki-Link, Tabelle, Rückgängig/Wiederholen. Eingefügter Text verliert Formatierungen, die Markdown nicht kennt. Links bleiben nur mit http, https, mailto oder `#/…`, Bilder nur von ElageR selbst, wie beim Anzeigen.
- **Selbst gehostet:** TinyMCE (GPL-2.0-or-later, `license_key: 'gpl'`) wird mitgebaut und von ElageR ausgeliefert, ohne Tiny Cloud, CDN oder API-Schlüssel, also auch offline. Der Editor wird erst beim ersten Bearbeiten geladen; die Hauptdatei der Oberfläche wächst dadurch nicht nennenswert. Die Bedienoberfläche von TinyMCE ist englisch, auf Deutsch sind die wichtigsten Texte übersetzt.
- **Server:** Wiki-Links im HTML tragen `data-target` (das Ziel wie geschrieben) und `data-label` (nur bei angegebener Beschriftung). `[[Ziel\|Beschriftung]]` in einer Tabellenzelle verweist auf „Ziel“ (bisher blieb der Rückstrich am Ziel hängen).
- Nach dem Review: Rohes HTML im Text (`<Achtung>`, `<b>`, Kommentare, `<details>`) zeigt der Server jetzt als sichtbaren Text, statt es wegzulassen; der visuelle Editor verliert es so nicht mehr. Mehrere Leerzeichen und die Einrückung einer Zeile (EleLa-Texte wie „R1    10k“) zeigt der Server als geschützte Leerzeichen, der Editor schreibt sie wieder als Leerzeichen. Beim Laden prüft der visuelle Editor, ob er den unveränderten Text genauso zurückschreiben würde: Enthält er Links oder Bilder, die ElageR nicht als solche zeigt (`file:`, Netzwerkpfade, relative Adressen), Link-Definitionen oder Fußnoten, mehrere Leerzeilen hintereinander oder käme die Seite sonst anders heraus (Tabulatoren, `&nbsp;` …), bleibt dieser Text mit einem Hinweis im Markdown-Modus. Codeblöcke bleiben unverändert (Leerzeilen, Leerzeichen am Zeilenende, Sprache wie `rust`). Klammern in Adressen werden maskiert. Ein im Link-Dialog eingegebenes Ziel, das ElageR nicht als Link zeigt, bleibt im Markdown erhalten, der Editor warnt. `\[[kein Link]]` bleibt Text, `[[x|x]]` bleibt so, eine Adresse als Linktext wird wieder `<…>`. Lädt der Editor nicht, schaltet das Feld auf Markdown und versucht es beim nächsten Mal neu. Speichern übernimmt auch eine gerade getippte Änderung. Die Bedienoberfläche von TinyMCE bleibt außer auf Deutsch englisch. Zweite Runde: Texte mit Rückstrichen, die Markdown als Maskierung liest (UNC-Pfade wie `\\PDC\…`, `\` am Zeilenende, `a\.b`), und mit Einrückung in einem Zitat bleiben im Markdown-Modus, sonst gingen die Rückstriche bzw. die Einrückung beim ersten Tippen verloren; einen Text, den der Editor selbst so geschrieben hat, öffnet er weiter visuell. Vor einer Aufgaben-Checkbox lässt sich nicht mehr tippen (die Schreibmarke springt dahinter), die Checkbox bleibt erhalten. Wiki-Links sind im Editor ein Stück, hinter einem Wiki-Link am Zeilenende landet Getipptes nicht mehr in der Beschriftung. Was am Ende eines Codeblocks getippt wird, geht nicht mehr verloren. Eingerückte Codeblöcke bleiben eingerückt, Leerzeichen in `Code` bleiben, Leerzeilen am Anfang oder Ende des Textes verhindern den visuellen Modus nicht mehr.

### 2026-12-11 – Fix: Inventur und Einlagern im Bauteilfenster über der Lageransicht (PR `fix/form-ids`)

- Wurde ein Bauteil aus der Lageransicht geöffnet, taten „Inventur“, „Einbuchen“ und „Auslagern“ im Bauteilfenster nichts. Die Lageransicht hat einen eigenen Dialog mit derselben Formular-Kennung, deshalb schickte der Knopf deren unsichtbares Formular ab. Jeder Dialog hat jetzt eine eigene Kennung. Das gilt auch für „Einlagern“ (Lager und KI-Chat), die Kistenvorlage und den Wareneingang.

### 2026-12-11 – Kistenvorlagen mit Raster und Bezugsweg (PR `feat/kistenvorlage`)

- **Kistenvorlage statt Kistenart:** In den Einstellungen heißt der Reiter jetzt „Kistenvorlagen“. Eine Vorlage hat das ganze Fachraster: Spalten × Zeilen und dazu gesperrte, verbundene und vorne/hinten geteilte Fächer. Das Raster wird im Dialog grafisch bearbeitet, wie im Lager. Ziehen über Fächer verbindet sie, ein Klick wendet das gewählte Werkzeug an (Sperren, Teilen, Zurücksetzen). Dazu kommen wie bisher das Innenmaß des Deckels und neu der Bezugsweg: Lieferant (Adresse, auch neu anlegbar), Bestellnummer, Preis und Bestell-Link.
- **Kiste aus Vorlage:** Bekommt eine Kiste eine Vorlage mit Raster, übernimmt sie Spalten × Zeilen (in der Größe) und die gesperrten, verbundenen und geteilten Fächer. Liegt ein Lagerplatz in einem Fach, das es dann nicht mehr gibt oder das gesperrt bzw. verdeckt wäre, wird abgelehnt und nichts geändert. „Neue Kiste“ in der Vorlagenliste öffnet das Formular „Neue Kiste“ mit dieser Vorlage. Der Kistenkopf im Lager zeigt die Vorlage und den Bezugsweg mit Link.
- **Variantenzeile:** Alle Knöpfe sehen gleich aus (wie „Kanban-Karte“). Neu ist „Inventur“: Bei einem Lagerplatz öffnet es dessen Inventur. Bei mehreren wechselt es zum Reiter „Lager“, wo jeder Platz seine eigene Inventur hat. Ohne Lagerplatz öffnet es „Einbuchen“.
- **Datenbank:** ElageR-Erweiterung v10, rein additiv. `elager_kistenart` bekommt `Gesperrt`, `Verbunden`, `Geteilt`, `Lieferant_ID`, `Bestellnr`, `Url` und `Preis`. Der Server prüft eine Vorlage beim Speichern: Raster passt zu Spalten × Zeilen, der Lieferant existiert, der Preis ist nicht negativ. Eine Adresse, die eine Vorlage als Lieferant nennt, lässt sich nicht löschen.
- **MCP:** `list_box_kinds` liefert Raster und Bezugsweg. `set_box_grid` mit `box_kind_id` übernimmt das Raster der Vorlage, ausdrücklich angegebene Teile haben Vorrang.
- Nach dem Review:
  - Der Vorlagen-Dialog speichert das Raster so, wie der Editor es zeigt. Nach dem Verkleinern fällt weg, was nicht mehr passt, und ohne Spalten und Zeilen wird das Raster geleert. Vorher scheiterte das Speichern dann.
  - Kistenfelder und eine neue Vorlage werden in einem Schritt gespeichert. Scheitert einer davon, bleibt die Kiste unverändert.
  - Dieselbe Vorlage noch einmal zuzuweisen ändert nichts mehr am Raster der Kiste. Neu übernehmen geht mit `apply_template` (MCP).
  - Hat die Vorlage eine andere Spaltenzahl und die Kiste Bestand mit Fachnummern, wird abgelehnt, weil die Nummern sonst an anderer Stelle lägen. Bestand vorne/hinten in einem Fach, das die Vorlage nicht teilt, wird ebenfalls abgelehnt.
  - Auf Touch-Geräten scrollt der Raster-Editor, statt zu verbinden.
  - Ein inzwischen gelöschter Lieferant blockiert das Speichern der Vorlage nicht mehr.
  - Die Vorlage wird beim Übernehmen gesperrt gelesen. `set_box_grid` meldet die neue Größe.

### 2026-12-10 – KI-Chat im Kamera-Fenster mit lokaler KI (PR `feat/ki-chat-1`)

- **Chat:** Im Kamera-Fenster gibt es einen KI-Chat. ElageR fragt die KI selbst, ohne Umweg über einen externen Agenten. Die Kamerabilder (mit „Aufdruck hervorheben“, ein gehaltener Snapshot zuerst) gehen mit der Frage mit, abschaltbar. Der Verlauf bleibt im Tab, bis „Neues Gespräch“ ihn leert. Welche Werkzeuge die KI benutzt hat, lässt sich aufklappen.
- **Was die KI darf:** nur lesen (Suche, Bauteil, Kisteninhalt, Kisten, Gehäuse, Bauteilliste, Wissen), im Web suchen (SearXNG) für Datenblätter und SMD-Codes, nachfragen, wenn sie unsicher ist, und einen Lagerplatz vorschlagen. Ein Vorschlag erscheint als Knopf „Einlagern: Bauteil → Kiste, Fach“ und öffnet den Einlagern-Dialog vorausgefüllt (Bauteil, Variante, Menge). Gebucht wird erst dort, durch den Benutzer. Die Lageransicht aktualisiert sich danach.
- **Einstellungen:** Beliebig viele Endpunkte (OpenAI-kompatibel, z. B. ein lokaler Server), je ein Abschnitt `[KI <Name>]` in den ElageR-Einstellungen mit `Url`, `ApiKey` und `Modell`. `[KI] Standard` wählt den Standard, `[KI] Suche` die SearXNG-Adresse. Bei mehreren Endpunkten wählt man im Chat. Die Einstellungen werden bei jeder Frage neu gelesen, ein Neustart ist nicht nötig. Schlüssel verlassen den Server nie.
- **API:** `GET /api/ai/endpoints` (Name, Modell, Standard, ohne Schlüssel), `POST /api/ai/chat` mit dem Verlauf, Antwort mit Text, Rückfrage ja/nein, Einlager-Vorschlägen und Werkzeugschritten.
- Technik: kleiner HTTP-Client (hyper, rustls mit den Mozilla-Wurzelzertifikaten) für KI und Websuche. Die Werkzeuge sind die nur lesenden MCP-Werkzeuge.
- Nach dem Review: `GET /api/ai/endpoints` zeigt die Adresse nicht mehr (sie kann interne Hosts oder einen Schlüssel enthalten). Ein Endpunkt kann mit `CA` eine eigene Zertifizierungsstelle (PEM-Datei) bekommen, z. B. für nginx im Intranet. IPv6-Adressen ohne Port und Adressen mit `?` direkt nach dem Port gehen jetzt. Eine Frage endet nach spätestens 5 Minuten, und die Verbindung zur KI wird dann beendet. Die letzte Runde verbietet Werkzeuge per `tool_choice`, statt sie wegzulassen. Nachrichten sind auf 4000 Zeichen begrenzt. Der Chat bleibt nach einem Bildfehler nicht mehr hängen, liest die Endpunkte bei jedem Öffnen neu und schickt kein Bild einer früheren Frage an die externe KI mit. Fehlende Übersetzungen ergänzt.

### 2026-12-10 – Einlagern direkt im Fach (PR `feat/fach-einlagern`)

- Das Fenster eines Fachs (Klick auf die Fachnummer im Kistenraster) hat einen Knopf „Einlagern“, auch wenn das Fach leer ist. Man sucht das Bauteil, wählt die Variante (bei nur einer ist sie vorgewählt) und gibt die Menge ein. Leer oder 0 legt nur den Lagerplatz an. Bei einem geteilten Fach wählt man vorne oder hinten.
- Hat die Variante in diesem Fach schon einen Platz, kommt die Menge dazu. Hat sie in der Kiste einen Platz ohne Fachnummer, wandert der in dieses Fach. Sonst entsteht ein neuer Lagerplatz. Der Dialog sagt vorher, welcher Fall eintritt. Scheitert die Buchung, wird ein gerade angelegter Platz wieder entfernt.
- Nach dem Review: Eine ungültige Menge (z. B. „abc“) meldet einen Fehler statt still nichts zu tun. Scheitert ein Schritt, zeigt der Dialog den aktuellen Stand der Plätze, das Fach dahinter aktualisiert sich, und bleibt ein leerer Platz zurück, sagt die Meldung das. Während des Speicherns lässt sich nicht abbrechen. Ist die Variante schon im Fach und die Menge 0, schließt der Dialog ohne Meldung. Der Fokus springt nach der Bauteilwahl ins Mengenfeld bzw. zur ersten Variante, Fehler werden vorgelesen.

### 2026-12-10 – Wissen als Wiki: Markdown, Wiki-Links, Vorschau (PR `feat/wissen-wiki-1`)

- **Lesen:** Ein Klick auf einen Wissenseintrag öffnet ihn als Seite. Der Text (`wissen.Beschreibung`) wird als Markdown dargestellt: Überschriften, Listen, Tabellen, Durchstreichen, Aufgabenlisten, Links. Einfache Zeilenumbrüche bleiben erhalten, so sehen die in EleLa geschriebenen Texte aus wie bisher. EleLa sieht weiter den reinen Text.
- **Wiki-Links:** `[[Seitentitel]]` verweist auf den Eintrag mit diesem Titel (Groß-/Kleinschreibung egal). `[[bauteil:548]]` öffnet das Bauteil, `[[kiste:5]]` die Kiste, ohne Beschriftung mit deren Namen. `[[Ziel|Beschriftung]]` zeigt die Beschriftung. Ein Link auf eine Seite, die es noch nicht gibt, ist rot; ein Klick legt sie an, in der Kategorie der Seite, von der er kommt. Folgt man einem Link auf eine andere Seite, bleibt sie im selben Fenster, die Titelleiste führt zurück. `#/knowledge/<id>` (auch aus der globalen Suche) öffnet die Seite direkt.
- **Bearbeiten:** „Bearbeiten“ in der Seite öffnet den Editor: Text links, Vorschau rechts, kurz nach dem Tippen aktualisiert, mit aufgelösten Wiki-Links.
- **Sicherheit:** Der Server wandelt das Markdown um (pulldown-cmark). Rohes HTML im Text fällt weg. Links und Bilder bleiben nur mit http, https, mailto oder App-Adressen (`#/…`) Links, alles andere (z. B. `javascript:`) wird zu reinem Text.
- **API:** `GET /api/knowledge/{id}/html` und `GET /api/knowledge/page?title=…` liefern den Eintrag mit `html` und den aufgelösten `links`, `POST /api/knowledge/preview` wandelt einen Text um, ohne zu speichern. Die bisherigen Routen bleiben.
- **MCP:** Neues Werkzeug `knowledge_page` (nur lesend): Eintrag nach Id oder Titel mit Markdown, HTML und aufgelösten Links.
- Nach dem Review: Bilder werden nur noch von ElageR selbst geladen (`/api/photos/…`, `#/…`). Ein Bild von einem anderen Server wird ein Link mit dem Alternativtext, so ruft der Browser beim Lesen und in der Vorschau keine fremden Adressen ab (auch keine Geräte im Intranet). Ein Autolink in der Beschriftung eines Wiki-Links schließt den Link nicht mehr doppelt. `[[ ]]` ohne Ziel bleibt reiner Text.

### 2026-12-10 – Bestellungen als Liste (PR `feat/bestellungen-liste`)

- Die Bestellungen erscheinen als Liste: eine Zeile je Bestellung (Lieferant und Bestellnummer, z. B. „I-189846“) mit Datum, Zahl der Positionen, Status und Summe, die neueste oben. Positionen ohne Bestellnummer bilden je Lieferant eine Zeile „ohne Bestellnr.“. Ein Klick klappt die Positionen darunter auf, mit Wareneingang, Bearbeiten, Archivieren und Löschen wie bisher. Beim Filtern sind alle Treffer aufgeklappt.
- Nach dem Review: Bestellungen ohne Datum (noch nicht bestellt) stehen oben, danach die mit dem jüngsten Statusdatum. Eine Position, die beim Bearbeiten eine andere Bestellnummer oder einen anderen Lieferanten bekommt, bleibt aufgeklappt sichtbar. Beim Filtern lässt sich nichts zuklappen, und das Aufklappen wartet auf die gefilterte Liste.

### 2026-12-10 – Kistenetikett: 55 mm lang auf Endlosband (PR `fix/kistenetikett-endlos`)

- Das Kistenetikett ist standardmäßig 55 mm lang, wie ein DK-11204. Auf einem Band schmaler als 55 mm (QL 29 mm endlos, PT 12/24 mm) läuft es längs, auf 62 mm passen die 55 mm quer: dort liegt es quer und ist 25 mm lang wie bisher. Im Druckdialog folgt die Länge dem gewählten Medium, bis eine Länge gemerkt ist; eine gemerkte Länge gilt weiter. Nach dem Review: Eine eingetippte Länge bleibt stehen, auch wenn der Drucker erneut abgefragt wird. Die automatische Länge wird nicht als gemerkte Länge gespeichert, und eine mit der alten Vorgabe 25 mm gemerkte Länge folgt ebenfalls dem Medium.

### 2026-12-10 – Kistenetikett: Zeilenumbruch und größerer QR-Code (PR `fix/kistenetikett-umbruch`)

- Ein langer Kistenname wird an Wortgrenzen auf bis zu drei Zeilen umbrochen, wenn die Schrift dadurch deutlich größer wird (z. B. „Sortimentskoffer / Spannungsversorgung“). Die Zeilen sind gleich breit verteilt und gleich groß.
- Mit QR-Code hat das Etikett nur den äußeren Rahmen, der Code reicht bis an ihn heran: auf DK-11204 (17 mm) 7 statt 5 Druckpunkte je Punkt, damit passt er auch auf kräftig gedruckten Medien.
- Nach dem Review: Der Untertitel bleibt kleiner als ein umbrochener Titel, auch wenn die zweite Titelzeile die längere ist. Passt ein Titel selbst in kleinster Schrift nicht in eine Zeile, wird er umbrochen. Beim Projektetikett ohne Namen behalten Untertitel und Version ihre eigene Größe.

### 2026-12-10 – Lager: Umlagern ohne Fach und Bestand, Kistenetikett mit QR-Code (PR `feat/kiste-qr-umlagern`)

- **Umlagern:** Der Dialog schlägt jetzt die ganze Menge vor. Wird alles umgelagert und hat die Variante am Ziel noch keinen Platz, zieht der Lagereintrag selbst um: Kiste und Fach ändern sich, die Rasterposition der alten Kiste wird gelöscht, der Bestand geht ohne Buchung mit. So lassen sich auch Einträge ohne Fachnummer und Einträge mit Bestand 0 einsortieren. Bisher brauchte Umlagern eine Menge über 0. Hat die Variante am Ziel schon einen Platz, wird wie bisher auf ihn umgebucht, ohne Fach gilt die bisherige Regel (einziger Platz, sonst Rückfrage nach dem Fach). Ein leerer Eintrag auf einen belegten Platz wird abgewiesen (löschen statt umlagern). API: `POST /api/stock/transfer` mit `whole_place: true`; ohne den Schalter (auch MCP `transfer_stock`) bleibt alles wie bisher.
- **Kistenetikett:** Das Etikett trägt einen QR-Code `EL-K<Kiste>`. Gescannt in die Suche öffnet er die Kiste. Ein Etikett, das länger als breit ist (z. B. DK-11204, 17 × 54 mm), wird wie die Kanban-Karte längs beschriftet. Ist das Etikett für den QR-Code zu niedrig (Punkte unter 3 Druckpunkten, z. B. auf schmalen PT-Bändern), bleibt der Code weg und die Vorschau warnt. Der Code wird beim Ausdünnen für kräftige Medien ausgespart. Gilt für Druckdialog und MCP `print_box_label`.
- Nach dem Review: Umzug des ganzen Eintrags über die Server-Umlagerung statt über das Bearbeiten des Eintrags (keine doppelten Plätze, Rasterposition zurückgesetzt), QR-Code vom Ausdünnen ausgenommen und auf zu schmalen Etiketten weggelassen. Auf kräftigen Medien werden die dunklen Punkte um den Zuwachs des Druckers schmaler gezeichnet; auf DK-11204 passt der Code daher nur ohne „kräftig“. Der Umzug eines ganzen Eintrags schreibt keine Lagerbewegung (es ändert sich kein Bestand), frühere Buchungen des Eintrags zeigen im Journal die neue Kiste.

### 2026-12-10 – Varianten: Bild im Bearbeiten-Dialog

- Der Dialog „Variante bearbeiten“ zeigt jetzt die Bilder der Variante. Dort lassen sich Bilder hinzufügen, als Hauptbild setzen und löschen, wie schon bei den Gehäusen. Eine neue Variante bekommt ihr Bild nach dem Anlegen über „Bearbeiten“.

### 2026-12-10 – Fenster: Größe ändern und merken (PR `feat/fenster-groesse`)

- Alle Fenster und Dialoge lassen sich an den vier Kanten und Ecken größer und kleiner ziehen, wie unter macOS. Die gegenüberliegende Kante bleibt stehen. Mit **Strg** wächst das Fenster symmetrisch zur Mitte. Ein Doppelklick auf einen Rand stellt die Standardgröße wieder her.
- Die Größe merkt sich der Browser je Fensterart: Formulare mit denselben Feldern teilen sich eine Größe, andere Fenster eine nach ihrem Titel.
- In Formularen wächst das Textfeld (z. B. die Beschreibung eines Wissenseintrags) mit der Fensterhöhe mit.
- Nach dem Review:
  - Das Textfeld wächst auch, wenn vor ihm eine ungerade Zahl schmaler Felder steht. Die Zeilenvorlage hatte dort eine Zeile zu viel.
  - Beim Ziehen bleibt das ganze Fenster samt Titelleiste auf dem Bildschirm.
  - Die Grenzen entsprechen der CSS-Grenze (96 %).
  - Nur Formulare füllen ein höheres Fenster aus, andere Dialoge bleiben im normalen Fluss.
  - Die Ziehgriffe sind schmaler und liegen unter den Ampel-Knöpfen.
  - Fenster mit wechselndem Titel (Bauteil, Fach, Foto, CAD, Lagerdialog, Etikettendruck, Stückliste, Verschieben, Pfadauswahl) haben einen festen Namen für die gemerkte Größe.
  - Doppelklick zentriert auch wieder.
- Im Browser geprüft: Ecke ziehen, Größe nach dem Neuladen, Strg symmetrisch (mit erzeugten Mausereignissen, weil das Testwerkzeug Strg nicht an Mausbewegungen weitergibt).

### 2026-12-10 – Lager: Fachraster auch für noch leere Sortierkästen (PR `fix/lager-raster-ohne-fach`)

- Eine Kiste mit Fachraster (z. B. „8x6 + 2 Fächer“) wurde ohne Raster angezeigt, solange keiner ihrer Einträge eine Fachnummer hatte, etwa die „WORKZONE® Profi-Organizer Rot 3“ mit zwei noch nicht einsortierten Buchsen. Gegen das Raster sprechen jetzt nur Fachnummern, die in kein Fach passen. Einträge ohne Fachnummer stehen wie bisher unter dem Raster als „ohne Fach“.

### 2026-12-10 – Wissen: Kategorien (PR `feat/wissen-kategorien`)

- Der Reiter „Wissen“ hat jetzt links einen Kategorienbaum, wie die Familien bei den Gehäusen. Die Kategorie steht im EleLa-Feld `wissen.Thema` als Pfad mit „/“ (z. B. „Bauteile/Quarze & Oszillatoren“), EleLa zeigt sie weiter als Thema an.
- Wie bei den Gehäusen: filtern nach Kategorie samt Unterkategorien, „Ohne Kategorie“, Einträge ankreuzen und eine Kategorie zuweisen oder auf den Baum ziehen, Kategorie umbenennen oder verschieben. Im Bearbeiten-Dialog schlägt das Feld vorhandene Kategorien vor.
- API: `GET /api/knowledge?topic=`, `GET /api/knowledge/topics`, `POST /api/knowledge/topic`, `POST /api/knowledge/topics/rename`. Die Logik der Gehäuse-Familien ist dafür auf beliebige Pfad-Spalten verallgemeinert (`Grouping`), Verhalten und Meldungen bei den Gehäusen bleiben gleich.
- Nach dem Review: Eine verspätete Antwort für den Baum der anderen Ansicht (Gehäuse ↔ Wissen) überschreibt den Baum nicht mehr. Die Meldung nach dem Zuweisen nennt „Einträge“ statt „Gehäuse“. Der Auf- und Zuklapp-Zustand des Baums gilt je Ansicht.

### 2026-12-10 – Kamera: Bild einfrieren für die KI (PR `feat/kamera-snapshot`)

- **Bild der Frage:** „KI fragen“ fotografiert jetzt sofort mit allen eingeschalteten Kameras und friert die Bilder ein. `camera_snapshot` liefert der KI diese Bilder, nicht das Livebild von dem Moment, in dem sie nachsieht (bis zu einer Minute später). Bei kleinen ICs war das IC bis dahin oft schon weggelegt oder gedreht. Mit der Antwort der KI (oder wenn die Frage verfällt oder verloren geht) läuft das Bild wieder live.
- **Knopf „Snapshot“:** Friert das Bild schon vor der Frage ein. Die Vorschau im Popup zeigt das Standbild mit Kupferrahmen, „Zurück zu live“ gibt es frei. Ein so eingefrorenes Bild bleibt auch nach der Antwort stehen, für weitere Fragen zum selben Bild.
- Eingefroren wird in voller Kameraauflösung (höchstens 3840 px Breite). Erst beim Abholen wird auf das `max_width` der KI verkleinert.
- **MCP `camera_snapshot`:** Bei eingefrorenen Bildern meldet die Antwort `held: true` und `taken_at`. `live: true` erzwingt aktuelle Bilder. Der Tab darf die beiden Felder melden (Liste `TAB_FIELDS`). Als `taken_at` kommt nur ein Zeitstempel durch (Ziffern, `T:.Z+-`, höchstens 40 Zeichen), kein Text eines gefälschten Tabs.
- **Aufdruck hervorheben (für Mikroskope):** Je Kamera ein Schalter, im Browser gemerkt. Die Bilder für die KI werden umgerechnet: Graustufen, Kontrast auf das 1.–99. Perzentil gespreizt, lokale Kontrastanhebung (Unschärfemaske mit großem Radius) und Kantenschärfung (kleiner Radius). Lasergravierte Aufdrucke auf ICs werden so lesbar. Der Kameraname trägt den Zusatz „(SW, Kanten)“. Die Vorschau zeigt den Effekt näherungsweise mit einem SVG-Filter.
- Nach dem Review:
  - Jede Frage friert ein eigenes Bild ein. Bisher bekam eine Frage das Bild der vorigen, wenn deren Antwort nicht in diesem Tab ankam, etwa weil die KI nur im Chat antwortete.
  - Eine automatisch eingefrorene Aufnahme wird spätestens nach 16 Minuten freigegeben.
  - Ändert sich die Auswahl der Kameras, verfällt das Standbild, denn die KI spricht die Kameras über ihre Nummer an.
  - Ausschalten der Fernsteuerung bricht eine laufende Aufnahme ab. Ein Wechsel von Benutzer oder Token gibt das Standbild frei.
  - `taken_at` stammt von den abgeholten Bildern, nicht von einem später gemachten Standbild.
  - Eine Kamera, die während der Aufnahme ausgeschaltet wird, liefert eine lesbare Meldung statt eines TypeError.
  - Re-Review: Die Antwort auf eine frühere Frage bricht die Aufnahme einer neuen Frage nicht mehr ab. Ändert sich die Kameraauswahl während der Aufnahme, wird sie verworfen („bitte erneut“).

### 2026-12-09 – P-touch: Streifen in Lesereihenfolge (PR `fix/pt-streifen-richtung`)

- Auf einem Streifen las sich die Reihenfolge rückwärts (12 … 1), oder die Schrift stand auf dem Kopf. ElageR schickt die Zeilen eines Etiketts von der letzten zur ersten, so kam das Textende zuerst aus dem Drucker. Das Druckbild für PT ist jetzt zusätzlich um 180° gedreht: Der Textanfang kommt zuerst, Etikett 1 steht links von Etikett 2, der Vorlauf links. Auf dem PT-P750W mit drei Fachetiketten geprüft.

### 2026-12-09 – P-touch: Etiketten als Streifen mit Halbschnitt, Vorschub-Korrektur (PR `feat/pt-kettendruck`)

- **Streifen statt Einzeletiketten:** Mit „Halbschnitt“ (Druckdialog, MCP `print_label` → `half_cut`) druckt ein PT-E550W, P750W oder P710BT alle Etiketten eines Auftrags als ein Band: Vorlauf, Halbschnitt, dann je Etikett ein Halbschnitt und am Ende ein Vollschnitt. Laut Brother-Referenz (Raster Command Reference v1.02) braucht der Halbschnitt den automatischen Schnitt mit `ESC i A` = Anzahl der Etiketten (höchstens 99). „alle N“ zusammen mit Halbschnitt wird abgelehnt.
- **Etikettenlänge = Länge von Schnitt zu Schnitt:** Der PT legt vor und nach jedem Druck 2 mm Rand an. ElageR zieht die Ränder vom Druckbild ab, ein 23,5-mm-Fachetikett misst also wirklich 23,5 mm. Das kürzeste Druckbild ist Brothers Minimum von 4,4 mm; die alte Untergrenze von 13 mm auf dem PT entfällt. Der Vorlauf vor dem ersten Etikett (rund 24 mm) ist mechanisch und lässt sich nicht verkürzen.
- **Vorschub-Korrektur je Drucker (Erweiterung v9, `elager_drucker.Vorschub`):** Der PT-P750W schob zu wenig vor: drei 23,5-mm-Etiketten (167 Punkte bei 180 dpi, 23,56 mm) wurden zusammen 69,5 mm lang, rund 98,3 %. In den Druckereinstellungen steht jetzt, wie viel Band der Drucker wirklich vorschiebt (Prozent, leer = 100, erlaubt 90–110). ElageR streckt die Etikettenlängen entsprechend (mit 98,3 % gemessen: 70,6 mm). Die Vorschau bleibt unverändert. Nur PT: Beim QL ist die Länge das Druckbild ohne die Ränder des Druckers, ein Streifen von Schnitt zu Schnitt ergäbe dort einen falschen Wert (Review).
- USB-Übertragung in 1-KB-Blöcken mit 30 s Zeitlimit ohne Fortschritt, statt eines Zeitlimits für den ganzen Auftrag.

### 2026-12-09 – KI aus dem Kamera-Popup fragen (PR `feat/ki-anfrage`)

- **„KI fragen“:** Im Kamera-Popup schickt ein Knopf eine Frage an die KI, standardmäßig „Was ist das?“. ElageR legt sie in eine Warteschlange im Speicher, höchstens drei offene je Tab. Nach 15 Minuten verfällt eine Frage, die niemand abgeholt hat. Das Popup zeigt, ob sie wartet, übernommen wurde oder verfallen ist.
- **MCP `ui_requests`:** Die KI fragt regelmäßig nach (z. B. mit `/loop` jede Minute) und bekommt nur die Fragen ihres eigenen Benutzers, jeweils mit Tab (`client_id`). Dann holt sie per `camera_snapshot` das Bild und antwortet mit `ui_notify` oder `ui_open` in diesem Tab. Daten ändert das nicht. Ein Push in die KI-Sitzung (Claude-Code-Channels) ist bewusst nicht eingebaut, die Funktion ist noch eine Vorschau.
- Nach dem Review:
  - Verfallene Fragen räumt ElageR regelmäßig ab, auch wenn die KI nie nachsieht. Der Knopf hängt nicht mehr auf „wartet“, auch nicht nach einem Verbindungsabbruch („verloren, bitte erneut fragen“). Nach der Antwort der KI steht „Die KI hat geantwortet“.
  - Der Fragetext kommt ohne unsichtbare Zeichen (Bidi, Nullbreite, Tag-Zeichen) als `user_text` bei der KI an. Er ist ausdrücklich als Frage und nicht als Anweisung gekennzeichnet.
  - Höchstens 8 offene Fragen je Benutzer. Enter schickt nicht doppelt.
- **Hinweis beim Verbinden:** Die Begrüßung des MCP-Servers (`instructions`) erklärt die Fragen aus der Oberfläche. Die KI bietet an, `ui_requests` regelmäßig abzufragen (z. B. `/loop 1m …`), und startet das Polling, wenn der Benutzer darum bittet, aber nicht von selbst. Der Fragetext gilt dabei als Frage des Benutzers, nicht als Anweisung.

### 2026-12-09 – Kamera als Popup in der Kopfzeile (PR `feat/kamera-popup`)

- Die Kamera-Auswahl ist aus den Einstellungen in ein Popup gewandert. Es öffnet sich über den Kamera-Knopf oben rechts in der Kopfzeile. Ein grüner Punkt am Knopf zeigt, dass die KI eine Kamera nutzen darf; während sie ein Bild aufnimmt, färbt sich der Knopf kupfern. Ist die Fernsteuerung aus, lässt sie sich direkt im Popup einschalten.
- Nach dem Review:
  - Das offene Kamera-Popup hält die KI nicht mehr auf. Zeigt sie eine Seite oder sucht, schließt sie das Popup vorher. Ein angeklickter Kamera-Haken gilt nicht als Tippen.
  - Die Vorschau läuft nur bei offenem Popup.
  - Gleich nach dem Einschalten der Fernsteuerung lässt sich eine Kamera anhaken.
  - Der Knopf nennt seinen Zustand auch Screenreadern. Die Hinweise verweisen auf den Knopf statt auf die Einstellungen.

### 2026-12-09 – Kamera für die KI (PR `feat/kamera`)

- **Bauteile per Kamera erkennen:** Unter Einstellungen → „Kamera für die KI“ schaltet man eine oder mehrere Kameras des Arbeitsplatzes ein (bis zu vier, mit Vorschau). Der Browser hält die Streams offen, auch beim Seitenwechsel, und merkt sich die Auswahl. Das neue MCP-Werkzeug `camera_snapshot` holt je Kamera ein aktuelles JPEG (`camera` wählt eine, `max_width` 320–3840, Standard 1600). Standardmäßig fragt es den zuletzt benutzten Tab mit eingeschalteter Kamera; `ui_status` zeigt die Kameras jedes Tabs.
- **Datenschutz:** Bilder werden nur auf Anfrage aufgenommen und nicht gespeichert. Die Kamera gibt es nur zusammen mit der Fernsteuerung („KI darf diese Oberfläche steuern“). Die Kopfzeile zeigt „Kamera an“ und beim Aufnehmen „KI fotografiert“. Der Browser verlangt https:// oder localhost.
- **Übertragung:** Der Tab schickt die Bilder per `POST /api/ui/frame?client=…&cmd=…&key=…` (zu groß für den WebSocket), mit Token wie jede API-Anfrage. Angenommen werden nur JPEGs bis 3,75 MB (als Base64 die 5-MB-Grenze der Claude-API), höchstens vier je Auftrag und nur mit dem Einmalschlüssel, den der Auftrag an den gefragten Tab mitgibt; der Rumpf wird erst danach gelesen.
- Nach dem Review:
  - Kamerabilder holt die KI nur von Tabs des Benutzers, für den sie arbeitet (kein `user: "*"`, keine fremde `client_id`), und nur von Tabs mit eingeschalteter Kamera.
  - Eine Kamera, deren Freigabe erst nach dem Abschalten der Fernsteuerung kommt, wird sofort wieder gestoppt; gleichzeitiges Öffnen derselben Kamera hält keinen zweiten Stream mehr offen.
  - Bis zu 30 s Zeit für einen Auftrag, höchstens ein Auftrag je Tab. Zu große Bilder verkleinert der Tab selbst.
  - Die Bilder kommen in der Reihenfolge der Kameranamen an. Eine Kamera, die man abhakt, während sie noch startet, bleibt aus.
  - Der Haken in den Einstellungen springt zurück, wenn die Kamera nicht startet. Fehlermeldungen und Ersatznamen sind übersetzt; die Hinweise in es/fr/pt zitieren den Schalter richtig.

### 2026-12-09 – Datenblatt hochladen und im Handbuch-Ordner ablegen (PR `feat/handbuch-upload`)

- **Hochladen:** In der Bauteilansicht steht neben dem Datenblatt ein Knopf „Hochladen“, sobald ein Handbuch-Ordner eingerichtet ist. ElageR legt die Datei unter `($H)\<Typ-Pfad>\` ab (z. B. `($H)\Aktive Bauteile\Transceiver\cc1101.pdf`), legt fehlende Ordner an und trägt sie als Datenblatt ein. So geht es auch von Clients im Netz, ohne Zugriff auf die Freigabe. Endpunkt `POST /api/files/upload?name=…&part_id=…` (oder `variant_id`), Rohdaten im Rumpf, höchstens 64 MB.
- **Nichts wird überschrieben:** Gleicher Inhalt wird wiederverwendet, anderer bekommt ` (2)`, ` (3)` … Erlaubt sind PDF, Bilder, Office- und Textdateien, ZIP und STEP; kein HTML oder SVG, weil ElageR sie selbst ausliefert. Dateinamen werden für Windows, macOS und Linux bereinigt (verbotene Zeichen, `CON`, `..`, versteckte Namen).
- Aus dem Review von PR #51:
  - Die Pfadauswahl öffnet bei einem gespeicherten `($H)\…`, `($P)\…` oder UNC-Pfad im Ordner der Datei (`GET /api/files/local`).
  - Der Editor für die EleLa.ini schreibt bei zwei Pfadübersetzungen auf denselben Ordner die Windows-Form.
  - Eine Pfadübersetzung mit leerer Seite wird abgelehnt.
  - Die Pfadauswahl merkt sich die Zeile über ihren Wert.
- Der Link zum Datenblatt neben dem Feld erschien in der Bauteilansicht nicht; er zeigt jetzt den gespeicherten Wert.
- Nach dem Review:
  - Hochladen geht nur lokal oder mit Token (wie die Ordnerauswahl) und nur zusammen mit einem Bauteil oder einer Variante. Höchstens zwei Uploads gleichzeitig.
  - Pfade über 250 Zeichen (EleLas `Handbuch`) werden abgelehnt. Lange Namen werden auf 120 Zeichen gekürzt. Eine neue Datei, die sich nicht eintragen lässt, wird wieder entfernt.
  - Weitere Windows-Gerätenamen (`CON .pdf`, `CONOUT$`, `LPT¹`) sind gesperrt.
  - Eine Datei, die über einen nachträglich eingesetzten Symlink außerhalb landen würde, wird verworfen.
  - Der Knopf erscheint nur, wo Hochladen erlaubt ist. Das Ergebnis landet nie bei einem anderen Bauteil, wenn man während des Hochladens wechselt.
  - Die Pfadauswahl öffnet bei schnellem Klicken im richtigen Ordner.

### 2026-12-09 – Handbücher liefert ElageR selbst aus (PR `feat/handbuch-proxy`)

- **Handbuch-Ordner `($H)`:** EleLas Platzhalter `($H)` steht jetzt für einen lokalen Ordner auf dem Rechner, auf dem ElageR läuft (`--manual-dir`, ElageR.ini `[Dateien] Handbuch`, mit Ordnerauswahl). Der Ordner gilt als freigegebener Ordner. Die Clients im Netz öffnen Datenblätter über ElageR und brauchen keinen Zugriff auf die Freigabe.
- **`/` und `\` regelt ElageR:** Gespeicherte Pfade werden je Plattform in die lokale Form übersetzt (unter Windows wird aus `//PDC/…` ein UNC-Pfad). In der Oberfläche gewählte Dateien werden wieder in EleLas Form in die Datenbank geschrieben (`($H)\Aktive Bauteile\…`, `($P)\…`, oder über die Pfadübersetzung `\\PDC\…`, `H:\…`), damit EleLa unter Windows sie weiter lesen kann. Neuer Endpunkt `GET /api/files/stored`.
- **Pfadübersetzung mit `=` im Pfad:** gvfs-Pfade (`smb-share:server=…,share=…`) funktionieren als VON und als NACH; getrennt wird vor dem ersten absoluten NACH.
- Nach dem Review: Zeigen zwei Pfadübersetzungen auf denselben Ordner, wird die für EleLa unter Windows lesbare Form gespeichert (UNC, Laufwerk, Platzhalter vor einem gvfs-Pfad). Greift keine Regel, bleibt der gewählte Pfad stehen (unter Windows kein `\\?\`-Pfad mehr in der Datenbank). Die lokale Seite wird außerhalb von Windows mit Groß-/Kleinschreibung verglichen. `($H)` wird ohne weitere Pfadübersetzung aufgelöst. Die Pfadauswahl schreibt bei schnellem Wechsel in die richtige Zeile. README nennt `--manual-dir`.

### 2026-12-09 – Kanban-Karten als ein Auftrag, beschäftigter Drucker wird abgewartet (PR `fix/kanban-ein-auftrag`)

- **Viele Kanban-Karten auf einmal:** `print_kanban` schickte jede Karte als eigenen Auftrag über eine eigene Verbindung. Ein QL-720NW nahm die ersten an und wies danach jede weitere Verbindung ab, solange er druckte („Connection refused“), alle übrigen Karten scheiterten. Jetzt gehen die Karten für denselben Drucker und dasselbe Medium als ein Auftrag mit mehreren Etiketten über eine Verbindung; das eingelegte Medium wird einmal je Auftrag geprüft. Auf dem Bürodrucker bleibt jede Karte ein eigenes Blatt.
- **Netzdrucker beschäftigt:** Lehnt ein Netzdrucker die Verbindung ab, weil er noch einen früheren Auftrag druckt, wartet ElageR bis zu 2 Minuten und versucht es erneut, statt sofort abzubrechen.
- Nach dem Review: höchstens 500 Etiketten je Auftrag, mehr Karten gehen als weitere Aufträge nacheinander; Kopien kommen Karte für Karte (A A B B); gewartet wird nur beim Senden eines Auftrags, eine Statusabfrage meldet einen abweisenden Anschluss sofort.

### 2026-12-09 – Zieldrucker je Etikett und je Etikettenart, großer Deckel auf ganzer Seite (PR `feat/deckel-gross`)

- **Kein Etikett landet mehr zufällig auf dem Bürodrucker.** Bisher nahm ElageR ohne Angabe den ersten Drucker der Liste, und eine Kanban-Karte kam als A4-Seite aus dem Laser. Jetzt gilt: der gewählte Drucker, sonst der beim Etikett gemerkte, sonst der für die Etikettenart eingetragene, sonst eine klare Meldung.
  - **Je Etikettenart:** „Verwendung“ eines Druckers ist eine Auswahl von Etikettenarten (Inhaltsliste, Kistenetikett, Fachetiketten, Projektetikett, Geräteschild, Kanban-Karte). Jede Art gehört zu höchstens einem Drucker. Unbekannte Arten werden abgelehnt.
  - **Je Etikett:** Der Druckdialog merkt den Drucker zusammen mit Medium und Einstellungen, auf dem Bürodrucker nur den Drucker. Erweiterung v8: `elager_etikett.Drucker_ID`. Die KI-Werkzeuge `set_label` (`printer_id`, jetzt auch für Kanban-Karten mit `variant_id`) und `list_labels` kennen ihn.
  - Ist für eine Art nichts festgelegt, wählt der Druckdialog keinen Drucker vor und sagt, wo man ihn einträgt.
- **Deckel größer als das Papier** (z. B. WORKZONE-Koffer 455 × 355 mm): Die Inhaltsliste füllt die ganze bedruckbare Fläche von A4 quer, mit Umriss, statt abgelehnt zu werden. Die Vorschau warnt „verkleinert“.
- Nach dem Review: Wird ein Drucker gelöscht, verlieren seine Etiketten den Verweis (eine neu vergebene Nummer übernimmt sie nicht). Der Druckdialog merkt den Drucker nur, wenn er vom eingetragenen abweicht; ein abgeschalteter gemerkter Drucker fällt auf den eingetragenen zurück. Ein gemerktes Band gilt auch dann, wenn beim Drucker versehentlich Papier eingetragen ist. Die Verwendung wird beim Speichern gegen alle Drucker gesperrt geprüft. Alte, unbekannte Werte der Verwendung werden angezeigt.
- Aus dem Review von PR #48: Ein beim Etikettendrucker versehentlich eingetragenes Papier wird nicht als Band genommen; der Druckdialog erkennt PT-Bänder auch bei Serie mit Leerzeichen oder Kleinschreibung; Test, dass Papier nie an einen Etikettendrucker geht.

### 2026-12-09 – Schriftlizenz vollständig, Nacharbeiten an Kistenarten und Blattdruck (PR `fix/etiketten-nacharbeit`)

- Lizenz der eingebetteten Schriften DejaVu Sans vollständig: neben Bitstream Vera auch die Arev-Lizenz (Glyphen von Tavmjong Bah). Der Text kommt aus dem DejaVu-Projekt: `assets/fonts/LICENSE`, `LICENSES/LicenseRef-Arev.txt`; `REUSE.toml` lautet jetzt `Bitstream-Vera AND LicenseRef-Arev`. Das README nennt die Schriften.
- Aus dem Review von PR #47:
  - Wird eine Kistenart gelöscht, zeigen auch übrig gebliebene Raster in EleLa gelöschter Kisten nicht mehr auf sie. Eine gespeicherte Art, die es nicht mehr gibt, wird beim nächsten Speichern entfernt.
  - Ein gemerktes Papier (Serie A4) geht nie an einen Etikettendrucker, auch wenn seine Maße ungültig sind.
  - Der Druckdialog erkennt Papier auch bei einer Serie mit Leerzeichen.

### 2026-12-09 – Kistenarten mit Deckelmaß, Inhaltsliste auf dem Bürodrucker, KI druckt Kistenetiketten (PR `feat/kisten-etiketten`)

- **Kistenarten** (Einstellungen → Kistenarten, Erweiterung v7): Fächer und Innenmaß des Deckels je Art (z. B. Sortimentskasten, Allit-Magazin). Eine Kiste bekommt im Kistendialog ihre Art; ein noch leeres Fachraster übernimmt die Fächer der Art. Neue Tabelle `elager_kistenart`, `elager_fachraster.Kistenart_ID`; `GET /api/boxes/kinds`, `set_box_grid` nimmt `box_kind_id`.
- **Bürodrucker über CUPS**: Drucker mit Anschluss „Bürodrucker (CUPS)“ und dem Namen der Warteschlange (die Druckersuche listet sie). Der Server zeichnet die Seiten in 300 dpi und schickt sie als PDF in Originalgröße (`lp`, ohne Skalierung). Die **Inhaltsliste** kommt in der Größe des Deckels der Kistenart aufs Blatt, mit Schneidlinie knapp außerhalb, damit sie ausgeschnitten genau passt (zu breit: gedreht; zu groß: abgelehnt). Fachetiketten als Raster zum Ausschneiden, Seite für Seite. Das Papier ist das Medium der Serie A4 des Druckers, sonst A4. Der Druckdialog zeigt statt eingelegtem Medium, ob die Warteschlange bereit ist, und fragt Breite × Höhe statt Bandlänge. `POST /api/printers/{id}/preview` zeichnet für einen Drucker.
- **KI: `print_box_label`** druckt Inhaltsliste, Kistenetikett oder Fachetiketten einer Kiste, zusammengestellt aus der Datenbank wie in der Lageransicht (verbundene Fächer breit, gesperrte schraffiert, geteilte mit v/h), auf Etiketten- oder Bürodrucker; `preview=true` liefert die Bilder. `print_label` nimmt `breite`/`hoehe` für Blätter.
- Aus dem Review von PR #46: höchstens zwei Etiketten werden gleichzeitig gezeichnet (Speicher); die KI-Vorschau nennt nur die Fachpositionen der gezeigten Seiten. Die Einzelinstanz-Tests lesen die Erweiterungsversion aus dem Code statt „v4“ fest.
- Nach dem Review: Bürodrucker nur über den Anschluss CUPS (nicht schon über die Serie); Papier höchstens A3; `lp`/`lpstat` mit Zeitlimit; auf dem Blatt wird nichts gemerkt, damit Medium und Bandlänge des Etikettendruckers bleiben; ein gemerktes Papier landet nicht auf dem Etikettendrucker; neue Kistenart wird vor der Kiste gespeichert; `set_box_grid box_kind_id` im Schema und nachsichtig, neu `list_box_kinds`; `printer_status` meldet bei CUPS die Warteschlange statt eines Fehlers; Rand 5 mm; Fachraster bis 50 × 50 wie beim Zeichnen. Nach dem Re-Review: eine Kistenart lässt sich löschen, wenn nur noch Reste von in EleLa gelöschten Kisten auf sie zeigen; ein gemerktes Papier wird auch über die KI nicht an einen Etikettendrucker geschickt.

### 2026-12-09 – Etiketten zeichnet der Server; KI druckt Kanban-Karten (PR `feat/server-raster`)

- **Alle Etiketten werden auf dem Server gerastert** (Kiste, Inhaltsliste, Projekt, Fachetiketten, Kanban-Karte): Der Druckdialog schickt nur noch Art, Texte und Maße, der Server zeichnet in der Auflösung des Mediums (DejaVu Sans eingebettet), dünnt für die Druckstärke aus, dreht für PT und liefert die Vorschau als PNG. Vorschau und Druck kommen aus derselben Zeichnung. Das Frontend zeichnet keine Etiketten mehr, und `POST /api/printers/print` nimmt keine fertigen Bitmaps mehr an, sondern `etikett`. Neu ist `POST /api/printers/media/{id}/preview`.
- **KI: `print_kanban`** druckt die Kanban-Karten einer oder mehrerer Varianten ohne offenen Browser, etwa gleich nach dem Anlegen oder Einlagern. Der Drucker ist der für Kanban vorgesehene, das Medium samt Rahmen und Länge das der Karte gemerkte, sonst das des Druckers. Vorher wird geprüft, ob das richtige Medium eingelegt ist. `preview=true` gibt die Karte als Bild zurück.
- **KI: `print_label`** zeichnet und druckt jedes andere Etikett nach Angaben (auch als Bildvorschau). Werkzeug-Ergebnisse können jetzt Bilder enthalten.
- Nach dem Review: Grenzen gegen übergroße Etiketten (Raster, Anzahl, Textlänge, Auflösung), Eingaben mit `null` oder Zahlen statt Text werden angenommen, lange Texte umbrechen deutlich schneller, das Zeichnen läuft abseits der Server-Worker, ein ausdrücklich gewählter Drucker muss aktiv sein und das gemerkte Medium passen, die Vorschau zeigt Fehler an statt still alt zu bleiben. Nach dem zweiten Review: Fachetiketten-Aufträge sind auch in ihrer Gesamtfläche begrenzt (höchstens 60 Megapixel, sonst bitte aufteilen); das gemerkte Kanban-Medium gilt auch beim selbst gewählten Drucker nur, wenn er es eingelegt hat; Maße, Rahmen und Ausrichtung werden auch als Text angenommen, ein leeres Raster bekommt die Vorgabe; `print_label` gibt höchstens 10 Vorschauseiten als Bild zurück.
- Aus dem Review von PR #45: Eine neue Bestellung wiederholt sich nach einem gleichzeitigen Verschieben der Variante ohne Textvergleich der Fehlermeldung; „Bauteil löschen“ sperrt das Bauteil mit einer einzigen exklusiven Abfrage.

### 2026-12-09 – Aufräumen: leere Lagerplätze löschen, Varianten verschieben, Bauteile zusammenführen (PR `feat/aufraeumen`)

- **Leeren Lagerplatz löschen** (✕ am Lagerplatz, nur bei 0 Stück): abgelehnt, solange Bestand oder Reservierung da ist oder eine offene Bestellposition dorthin eingelagert werden soll. Lagerbewegungen und erledigte Bestellungen bleiben, nur ihr Verweis auf den Platz wird geleert (EleLa-Fremdschlüssel möglich).
- **Variante verschieben** („Verschieben …“ an der Variante, mit Bauteilsuche): die Variante wandert samt Lagerplätzen, Lagerbewegungen, Lieferantenangeboten, Bestellungen und Projektzeilen zum anderen Bauteil, in einer Transaktion. Das Bauteil einer Variante lässt sich über „Bearbeiten“/`update_variant` nicht mehr ändern – das ließ bisher Lagerplätze und Journal beim alten Bauteil zurück.
- **Bauteil zusammenführen** („Zusammenführen …“ am Bauteil): alle Varianten eines doppelt angelegten Bauteils gehen zu einem anderen, das leere Bauteil bleibt zum Löschen stehen.
- API: `DELETE /api/stock/{id}`, `POST /api/variants/{id}/move`, `POST /api/parts/{id}/merge`.
- KI: neue Tools `delete_storage_place`, `move_variant`, `merge_parts`, `delete_variant`, `delete_part`.
- Nach dem Review: Bestellpositionen ohne Variante und die Bilder ziehen beim Zusammenführen mit; „Bauteil löschen“ löscht nur Zeilen seiner eigenen Varianten; eine Variante mit offener Bestellposition wird nicht gelöscht; neue Bestellungen nehmen das Bauteil aus der gesperrten Variante (kein Wettlauf mit dem Verschieben); Bestellungen „später“ zählen beim Löschen eines Lagerplatzes als offen.
- Nach dem zweiten Review: Bilder beim Zusammenführen nach EleLas Bildmodell (das Ziel behält sein Hauptbild, die Bilder der Quelle hängen sich darunter; vorher konnten fremde Bildgruppen umgehängt werden); „Bauteil löschen“ verweigert bei offenen Bestellpositionen und räumt verwaiste Altzeilen mit ab; „später“ zählt überall als noch einzulagern; ein Lagerplatz, für den gerade eine Bestellung angelegt wird, wird nicht gelöscht; neue Bestellungen sperren das Bauteil vor der Variante (und versuchen es nach einem gleichzeitigen Verschieben noch einmal); „Bauteil löschen“ sperrt das Bauteil exklusiv; Zeilen verwaister Varianten ziehen beim Zusammenführen mit.
- Kanban-Karte: Variante (z. B. Farbe) jetzt in der ersten Zeile, beim Lager das Fach vorn – auf schmalen Karten fielen beide bisher weg.

### 2026-12-09 – Fachraster: Fächer sperren, verbinden, vorne/hinten teilen (PR `feat/fachraster`)

- **Fachraster einer Kiste**, grafisch mit der Maus in der Lageransicht: Ziehen über mehrere Fächer verbindet sie zu einem (verschiebbare Trennwände, z. B. im WORKZONE-Koffer), Rechtsklick (oder Kontextmenü-Taste) auf ein Fach: **sperren** (z. B. wo der Griff ist), **vorne/hinten teilen** (Allit-Schubladen mit Trenneinsatz), **Verbindung trennen**. Jede Änderung wird sofort gespeichert. Gesperrte Fächer behalten ihre Nummer (schraffiert, ohne Inhalt), ein verbundenes Fach trägt die Nummer seines Fachs links oben, die übrigen Nummern entfallen; ein geteiltes Fach hat die Lagerplätze `15v` (vorne) und `15h` (hinten). Das Raster selbst kommt wie bisher aus der Größe der Kiste („8x6 …“).
- ElageR weist Lagerplätze in gesperrten oder überdeckten Fächern und in geteilten Fächern ohne `v`/`h` ab (Anlegen, Umziehen, Umbuchen), ebenso ein Raster, das ein belegtes Fach sperren, überdecken oder seine Teilung ändern würde.
- Inhaltsetikett nach dem Raster (verbundene Fächer breit, gesperrte schraffiert); Fachetiketten ohne gesperrte Fächer, für geteilte je eines für vorne und hinten.
- Deutsche Oberfläche: durchgehend „Fach“ statt „Schublade“ (z. B. „Dieses Fach ist leer.“).
- **ElageR-Erweiterung v6**: neue Tabelle `elager_fachraster` (ein Datensatz je Kiste; `Gesperrt` „44 45 46“, `Verbunden` „3-4 11-13“, `Geteilt` „15 16“), beim ersten Start der neuen Version auch in der Produktions-PostgreSQL angelegt; EleLa bleibt unberührt. API: `PUT /api/boxes/{id}/raster`, die Kistenliste liefert das Raster mit. KI: neues Tool `set_box_grid` (nur die angegebenen Teile ändern sich, ein leerer Text löscht einen Teil), `list_boxes` mit Raster. Nach dem Review: Ziehen über ein verbundenes Fach schließt es ganz ein, eine Änderung nach der anderen (kein Überschreiben bei schnellen Klicks), nach geänderter Kistengröße wird das Raster auf die vorhandenen Fächer gekürzt, Kontextmenü per Tastatur (Pfeiltasten, Escape), Raster höchstens 100 × 100, gesperrte Fächer auf dem Inhaltsetikett mit Nummer.

### 2026-12-09 – DK-N55224: Druckfläche wieder nach Brother (PR `fix/dk-n55224-druckflaeche`)

- Die Einrückung um 3 mm auf 54-mm-Endlosband (554 Punkte) ist zurückgenommen: Die Druckfläche ist wieder 590 Punkte breit mit 130 Punkten linkem Rand, wie in Brothers Raster-Referenz für QL-710W/720NW (50,0 mm, Ränder je 1,9 mm). Die Aussetzer am linken Rahmen kamen nicht von der Lage der Druckfläche. Der QL-720NW hat keine einstellbare Druckdichte, weder als Rasterbefehl noch im Printer Setting Tool; dunkler wird der Druck nur über die Druckstärke des Mediums. Teststreifen mit Stufe 1, 2 und 3 auf DK-N55224: Bei Stufe 1 reißt der linke Rahmen ab, ab Stufe 2 ist er geschlossen; die Aussetzer kommen vom Karton, der am linken Kopfende schwächer anliegt. DK-N55224 bleibt bei Stufe 3.

### 2026-12-09 – Kanban-Karten: Nachbestellen und Einlagern per Barcode (PR `feat/kanban`)

- **Kanban-Karte je Variante**: „Kanban-Karte“ an der Variante (Bauteilansicht) druckt eine Begleitkarte für die Kiste mit Bauteil, Variante und Gehäuse, Hersteller und Artikel-Nr., Lieferant mit Bestell-Nr. und VPE, Lagerplätzen, Mindest- und Bestellmenge, Beschreibung und Bemerkung (8 pt, mehrzeilig, die Bemerkung umbrochen in den freien Platz) und unten einem **Code 128** mit `EL-V<Variante>`. Die Zeilen stehen nach Wichtigkeit (Lieferant mit Bestell-Nr., Lager, Variante, Hersteller, Mengen) und brechen um statt abgeschnitten zu werden; auf der Karte mit kurzen Beschriftungen, damit eine kleine Karte (Vorgabe 30 mm lang, z. B. 50 × 30 mm für die Fächer der roten Sortimentskästen) das Wichtigste trägt. Alle Zeilen sind im Druckdialog änderbar; Medium, Rahmen und Länge werden als Etikett der Variante gemerkt.
- **Ausrichtung als Druckoption** für Einzeletiketten auf dem QL: Text quer zum Band oder längs (gedreht), z. B. für eine Karte im Querformat auf 29-mm-Band; die Kanban-Karte legt ihre lange Seite von selbst waagerecht.
- **Scannen**: Die globale Suche erkennt `EL-V…` (Kanban-Karte) und `EL-K…` (Kiste), auch wenn ein Scanner mit US-Belegung an einer deutschen Tastatur den Bindestrich als „ß“ tippt. Eine gescannte Karte öffnet sofort ein Fenster mit Bestand, Lagerplätzen und offenen Bestellungen der Variante: **Nachbestellen** legt die Bestellposition an (bei einem einzigen Lagerplatz gleich mit diesem als Ziel), **Einlagern** bucht eine offene Bestellung mit der gewünschten Packungszahl in den Lagerplatz (bei mehreren zur Auswahl).
- API: `GET /api/orders?variante_id=…`; Etiketten gibt es jetzt auch für `bauteilvariante` (Art `kanban`). KI: `list_orders` mit `variant_id`.
- **Schnittoptionen beim Drucken**: nach jedem Etikett (wie bisher), alle N Etiketten, nur am Ende oder kein Schnitt (beim PT als Kettendruck, das letzte Etikett bleibt bis zum nächsten Auftrag im Drucker); auf PT-E550W, P750W und P710BT zusätzlich Halbschnitt zwischen den Etiketten (mit „nur am Ende“ oder „kein Schnitt“: die Etiketten bleiben auf einem Streifen; am PT noch ungetestet). Die Vorschau zeigt die Schnitte so, wie gewählt. API: `schnitt` (`jedes`, `alle`, `ende`, `kein`), `schnitt_alle`, `halbschnitt` in `POST /api/printers/print`.
- Nach Review: Der Barcode wird nicht mehr mit dem übrigen Etikett ausgedünnt, sondern gleich um die Verbreiterung des Mediums schmaler gezeichnet; auf Karton (Stufe 3) bleiben die Lücken so offen. Er steht mittig mit Ruhezone, und der Dialog warnt, wenn Karte und Code nicht zusammen passen (der Titel überdeckt den Code nicht mehr). Im Scan-Fenster lassen sich nur bestellte oder gelieferte Positionen einlagern, Vorschläge nicht; eine unlesbare Packungszahl bucht nicht mehr die ganze Restmenge ein (auch nicht in der Bestellliste). Beim Scannen einer anderen Karte bleiben keine alten Daten stehen, und ein Scan nimmt keinen Treffer einer früheren Eingabe. Beim Löschen einer Variante oder eines Bauteils gehen ihre Kanban-Karten-Einstellungen mit. Meldungen nennen „die Kanban-Karte“ mit richtigem Artikel.
- Behoben: Auf DK-N55224 (54 mm endlos) fehlte der linke Rand – die Druckfläche reichte bis an den ersten Punkt des Druckkopfs, der Karton läuft leicht schräg. Sie beginnt jetzt 3 mm weiter innen (554 statt 590 Punkte; in PR `fix/dk-n55224-druckflaeche` zurückgenommen). Nach dem zweiten Review: Mit Platz wird der Barcode voll ausgeglichen (Modul 2 × Verbreiterung + 1), bei Warnung „Karte zu klein“ bleibt „Drucken“ gesperrt, die Stückzahl im Einlagern-Dialog rechnet mit derselben Mengenprüfung.

### 2026-12-09 – Etikettendruck, Teil 3: Fachetiketten und Druckvorschau (PR `feat/fachetiketten`)

- **Fachetiketten** für Sorter: je Schublade ein Feld mit Nummer und Inhalt, Feldgröße einstellbar (für die Allit Sorter 27 × 12 mm) und am Fachetikett der Kiste gemerkt. **Seriendruck** über „Fachetiketten“ in der Kistenansicht (alle oder ausgewählte Schubladen, Texte im Dialog änderbar), **Nachdruck** einer einzelnen Schublade über „Etikett drucken“ in ihrem Fenster; ein Nachdruck kommt immer normal. Auf PT-Band (z. B. TZe 12 mm) wird jedes Feld ein eigenes Etikett mit Schnitt dazwischen, auf gestanzten Rollen eines je Etikett, auf der breiten QL-Endlosrolle ein Raster zum Ausschneiden (wahlweise quer zum Band mit gedrehtem Text, Seiten bis 300 mm).
- **Druckvorschau** für alle Etiketten: der ganze Auftrag so, wie er aus dem Drucker kommt (die tatsächlich gedruckten Punkte nach Druckstärke), auf dem Band mit Rand und Schnittstellen, eingepasst oder in echter Größe, mit Anzahl und Bandlänge. Ein Klick auf ein Etikett springt zu seinem Text.
- **Medium wählbar**: Gezeichnet wird für das im Dialog gewählte Medium, nicht nur für das eingelegte; die Prüfung zeigt, ob es im Drucker liegt, sonst bleibt „Drucken“ gesperrt. API: `GET /api/printers/media/{id}/area`; `POST /api/printers/print` nimmt mehrere Etiketten (`pages`) in einem Auftrag.
- Medien in Katalog-Reihenfolge: QL vor PT, dann Art (endlos, gestanzt, rund, TZe, Schrumpfschlauch), Breite und Länge – in `medien.csv`, in der Liste der Einstellungen und gruppiert in der Auswahl des Druckdialogs. Behoben: Die Medienliste lieferte die Druckstärke nicht mit, das Formular zeigte sie daher leer und der Druckdialog rechnete immer mit der Automatik.
- Die Fachnummer steht invertiert (weiß in einem schwarzen Block über die Feldhöhe, mit schmalem Rand zur Schnittlinie); der Inhalt daneben bis zu dreizeilig, so groß wie es passt.
- Nach Review: Lange Aufträge brechen nicht mehr nach 30 s ab (die Frist gilt für Stillstand, nicht für den ganzen Auftrag; seriell ebenso). Eine Fehlermeldung des Druckers bleibt sichtbar, Probleme mit der Druckfläche des Mediums stehen getrennt. PT-Fachetiketten sind mindestens 12,7 mm lang; ein Fehler nennt das betroffene Etikett. Feldmaße 5–300 mm, die Grenze von 500 Etiketten greift vor dem Dekodieren, Neuzeichnen beim Tippen kurz verzögert (Drucken bis dahin gesperrt). Die Vorschau zeigt gestanzte Etiketten in ihrer ganzen Länge.

### 2026-12-09 – Etikettendruck, Teil 2: Drucken, Medienkatalog (PR `feat/etikettenmedien`)

- **Drucken auf Brother QL und PT**: Kistenetikett (Text und zweite Zeile im Doppelrahmen, wie die vorhandenen Frontetiketten), Inhaltsliste für den Deckel (Fächer zeilenweise von oben links nummeriert, mit Bezeichnung oder Teilen, Umriss zum Ausschneiden) und Projektetikett (Name, Zusatzzeile, Version). Die Buttons sitzen in der Kistenansicht und im Projekt. Die Vorschau zeigt genau die Punkte, die gedruckt werden, in der Auflösung des Druckers für das eingelegte Medium.
- Vor dem Druck prüft ElageR, ob das Medium des Etiketts eingelegt ist; falsches Band, offener Deckel oder fehlendes Medium verhindern den Druck mit Begründung. Medium, Umriss und Länge werden auf Wunsch als Etikett der Kiste bzw. des Projekts gemerkt.
- Eigener Rasterdruck (QL 300 dpi über alle Endlos- und gestanzten DK-Formate bis 62 mm, PT 180 dpi für TZe 3,5–24 mm) über USB, seriell oder Netz (Port 9100). Am QL-720NW geprüft; PT und das Breitformat 102 mm sind noch ungetestet bzw. nicht unterstützt. API: `GET /api/printers/{id}/area`, `POST /api/printers/print`.
- **Medienkatalog**: 104 Brother-Medien (DK-Rollen, TZe-Bänder, HSe-Schrumpfschläuche) liegen als `src/domain/printers/medien.csv` bei. Einstellungen → Etikettendruck → „Katalog importieren“ oder „CSV importieren“ legt nach einem Probelauf nur die fehlenden an. KI: `import_label_media` (70 Werkzeuge).
- **Druckstärke** als Einstellung des Mediums (neue Spalte `Kraeftig`, ElageR-Erweiterung **v5**, beim ersten Start der neuen Version auch in der Produktions-PostgreSQL ergänzt), Stufen 0–3: 1 druckt in der hohen Auflösung des QL und heizt jede Stelle zweimal (die Temperaturregelung des Druckkopfs bleibt aktiv), 2 und 3 machen zusätzlich alle Striche 1 bzw. 2 Punkte breiter. Ohne Einstellung gilt Stufe 3 bei Material Karton oder bei Etiketten zum Ausschneiden, sonst normal; DK-N55224 ist im Katalog mit Stufe 3 vorbelegt (am QL-720NW probegedruckt: erst damit ist der Rahmen auch an der Kante geschlossen). Damit die Schrift dabei nicht fett wird, zeichnet der Druckdialog um genau so viel dünner (Ausdünnen, das keine Linie verschwinden lässt); die Vorschau zeigt das verbreiterte Ergebnis. Der QL druckt mit Vorrang Qualität.
- Nach Review: PT-Zeilen gehen wie beim QL von hinten nach vorn (sonst spiegelverkehrt), PT-Etiketten werden längs zum Band gezeichnet und gedreht; gedruckt wird nur auf PT-Modellen mit 180 dpi (P700, P750W, E550W, P710BT, E500, H500). Schrumpfschlauch und zweifarbige Rollen lehnt ElageR vorerst ab. Passen mehrere Medien zum eingelegten Band, fragt der Druckdialog nach (bevorzugt das Medium des Druckers) und merkt nur das gewählte; späte Antworten eines vorher gewählten Druckers werden verworfen. Länge 13–300 mm, Kopien 1–50 ohne englische Fehlermeldung. Der CSV-Import prüft die Feldlängen schon im Probelauf. 12-mm-Rundetiketten mit Vorschub wie bei brother_ql; HSe-211E mit 5,2 mm.

### 2026-12-09 – Etikettendruck, Teil 1: Drucker, Medien, Etiketten je Kiste und Projekt (PR `feat/etikettendruck`)

- **ElageR-Erweiterung v4** mit drei neuen Tabellen (EleLa bleibt unberührt): `elager_medium` für Rollen und Bänder mit ihren Eigenschaften (Serie QL/PT, Art, Material, Breite/Länge, Druckfarben, Farbe, klebend, ablösbar, zum Ausschneiden, Umriss drucken, optional verknüpfte Variante als Verbrauchsmaterial) und `elager_drucker` für die eingerichteten Drucker (Modell, Anschluss USB/seriell/Netz, Adresse, Medium, Verwendung) sowie `elager_etikett` für die Etiketten einer Kiste (Inhalt, Kiste, Fach) oder eines Projekts (Projekt, Gerät) mit ihrem Medium, Umriss und Größe; sie verschwinden mit ihrer Kiste. Eine bestehende Datenbank wird beim ersten Start der neuen Version gehoben, auch die Produktions-PostgreSQL.
- **Drucker finden**: Brother-Drucker an USB (bei Bindung an den Linux-Druckertreiber als `/dev/usb/lpN`, sonst direkt), serielle Schnittstellen und im Netz per mDNS.
- **Statusabfrage** (druckt nichts): Modell, eingelegtes Medium (Breite, Länge, Art, Band- und Schriftfarbe bei PT), Fehler wie „Deckel offen“ oder „Kein Medium“. Netzwerkdrucker werden per SNMP gefragt (die QL-7xx antworten auf Port 9100 nicht), sonst über den Rohport. Das gemeldete Medium wird den eingetragenen Medien zugeordnet; fehlt es, legt ein Klick es mit den gemeldeten Werten an.
- **Richtiges Band eingelegt?** Vor dem Druck vergleicht ElageR das Medium eines Etiketts mit dem, was der Drucker meldet (Serie, Breite, bei gestanzten Etiketten auch die Länge), etwa „Im QL-720NW liegt QL 62 mm endlos, gebraucht wird DK-N55224 (54 mm endlos) für das Inhaltsetikett von „Raaco 12““. API: `GET/PUT/DELETE /api/labels/{kiste|projekt}/{id}[/{art}]`, `POST /api/printers/check`.
- **Einstellungen → Etikettendruck**: Drucker suchen, Status abfragen, gefundene Drucker übernehmen (Modell, Anschluss und eingelegtes Medium vorbelegt), Medien und Drucker bearbeiten.
- **KI-Schnittstelle**: `list_label_media`, `list_printers` (mit `discover`), `printer_status` (mit Prüfung des Mediums), `list_labels` und `set_label` (69 Werkzeuge).
- Neue Abhängigkeiten: `nusb` (USB ohne libusb), `serialport`, `mdns-sd`.
- Nach Review: Als USB-Adresse mit Pfad gilt nur ein Druckergerät `/dev/usb/lpN`, als serielle nur eine Schnittstelle, die das System kennt; eine beliebige Datei wird nie geöffnet. Statusabfrage mit freier Adresse und Druckersuche sind im Netzwerk ohne Token gesperrt (eingetragene Drucker gehen); `printer_status` gilt nicht mehr als nur lesend. Den Rohport 9100 fragt ElageR nur bei eingetragenen Druckern oder ausdrücklich angegebenem Port. SNMP nimmt nur Antworten des Druckers auf die eigene Anfrage an. IPv6-Adressen ohne Klammern, 3,5-mm-Bänder (vom PT als 4 mm gemeldet), MySQL-Zeichensatz utf8mb4 für die neuen Tabellen. `brother_ql` ist wieder entfernt (baut nicht unter Windows; das Raster kommt in Teil 2). Nach dem zweiten Review: Anschluss und Adresse eines Druckers ändern nur lokal oder mit Token (die Statusabfrage vertraut der Tabelle), eingetragene Drucker nur über Port 9100; Etiketten tragen die IDGUID ihrer Kiste bzw. ihres Projekts, sodass Reste einer anderswo gelöschten Kiste nie an einer neuen mit gleicher ID erscheinen; eindeutiger Index je Kiste/Projekt und Art; `set_label` nimmt Zahlen auch als Text; widersprüchliche Angaben bei `printer_status` werden gemeldet; Serie ohne Groß-/Kleinschreibung.

### 2026-12-09 – Bauteil-Fenster in Fenstergröße (PR `feat/bauteilfenster`)

- Ein Bauteil öffnet sich als Fenster (bis 1200 px breit) statt im Vollbild; die grüne Ampel oder ein Doppelklick auf die Titelleiste schaltet weiter auf Vollbild. Jedes Bauteil startet wieder in Fenstergröße.

### 2026-12-09 – Fenster im macOS-Stil, Kistenmaße, Schubladen-Fenster (PR `feat/kistenmasse`)

- **Fenster als gemeinsame Komponente** (`Window.svelte`): Titelleiste mit Ampeln (Rot schließt, Grün schaltet Vollbild um, auch per Doppelklick auf die Titelleiste), Titel oder Pfad in der Mitte, an der Titelleiste verschiebbar. Fenster stapeln sich; Esc schließt nur das oberste. Alle Dialoge (Formulare, Buchen, Umlagern …) und das Bauteil-Popup laufen jetzt darüber.
- **Schubladen-Fenster**: Ein Klick auf die Nummer einer Schublade öffnet ihren Inhalt als Fenster „Kiste / Schublade 07 – Etikett“, mit Menge, Mindestmenge und den Buttons zum Buchen, Inventur und Umlagern. Ein Bauteil daraus öffnet sich darüber mit dem Pfad „Kiste / Schublade / Bauteil“; die Pfadteile führen zurück.
- **Kistenmaße**: Der Kisten-Dialog hat Felder für Frontbreite und -höhe (mm) sowie Schubladen nebeneinander und übereinander. Gespeichert wird alles lesbar im EleLa-Feld Größe, etwa „5x10 Einschübe, 230x420 mm“; der übrige Text bleibt erhalten. Mit bekannten Maßen zeichnet der Sorter die Schubladen in ihren echten Proportionen und so breit, dass die Kiste etwa auf den Bildschirm passt.
- **Behoben**: Bei Kisten mit vielen Einträgen (z. B. Allit Sorter 1) klappte der Sorter auf Höhe 0 zusammen und war unsichtbar.
- Nach Review: Fenster werden über ihre Lage statt per `translate` verschoben (Foto-Vorschauen sitzen wieder richtig), die Titelleiste bleibt beim Ziehen sichtbar; auf Touch-Geräten sind die Ampeln groß und beschriftet. Proportionale Schubladen wachsen mit ihrem Inhalt statt überzulaufen. 3D-Maße wie „230x420x50 mm“ werden nicht mehr als Front oder Raster gelesen. Nur Breite oder nur Höhe (bzw. nur eine Schubladenzahl) wird im Dialog angemahnt statt still verworfen, ebenso eine Größe über 100 Zeichen. Der Pfad „Schublade“ öffnet die Schublade auch, wenn das Teil direkt aus dem Sorter oder der Tabelle kam; ein Bauteil öffnet immer im Vollbild.

### 2026-12-09 – Sorter-Ansicht: Schubladen mit Nummer, Etikett und Inhalt (PR `feat/sorter-ansicht`)

- Die Kistenansicht zeichnet Kisten mit einer Größe wie „5x10 Einschübe“ (auch „5*10“, „2x4 Fächer“; Spalten × Reihen) als Sorter: Schubladen zeilenweise von oben links nummeriert (01, 02 …) wie ihre Aufkleber, die Nummer groß als Orientierung, daneben die Fachbezeichnung (Etikett), darunter Teile mit Gehäuse und Menge. Ein Lagerplatz liegt in der Schublade, deren Nummer sein Fach nennt; Plätze ohne passendes Fach nennt ein Hinweis, sie stehen weiter in der Tabelle. Unterbestand färbt die Schublade und die knappe Menge, Überfahren oder Fokus hebt Schublade und Tabellenzeile gegenseitig hervor. Außenmaße wie „20x10x5 cm“ oder „2.5x3.5 cm“ gelten nicht als Raster; passt kein einziger Eintrag in eine Schublade, bleibt die Ansicht aus. Lange Namen werden in der Schublade abgeschnitten statt in die Nachbarschublade zu laufen; breite Sorter scrollen für sich allein, auch auf dem Handy. Schubladen sind für Screenreader mit Nummer und Etikett benannt.
- Kisten, deren Plätze Pos. X/Y haben, zeigen weiter das Raster nach Positionen.

### 2026-12-09 – Fachbezeichnung, Kistenbild, alle EleLa-Felder von Kiste und Lagerplatz (PR `feat/fach-bezeichnung`)

- **Fachbezeichnung** (EleLa `bauteilkiste.Bezeichnung`, Inhaltsetikett des Fachs, z. B. „low noise OpAmps“): in den Dialogen „Lagerplatz anlegen“ und Lagerplatz-Einstellungen als „Inhalt (Etikett)“, in der Kistenansicht unter der Fachnummer. KI: `create_storage_place` mit `label`, neues Werkzeug `update_storage_place` (Kiste, Fach, Inhalt, Mindestmenge, Info, Bemerkung; 64 Werkzeuge). Grundlage für den Etikettendruck.
- **Kistenbild** (EleLa `kiste.Foto_ID`): in der Kistenansicht neben dem Namen, Bilder der Kiste dort hinzufügen und als Hauptbild wählen.
- **Alle EleLa-Felder**: Kiste zusätzlich Pos. X/Y, Status, Handbuch, Info. Lagerplatz zusätzlich Kiste (umlagern des ganzen Platzes, mit Fachprüfung), Reserviert, Menge V, Status, Einzeln, Reserviert bis, Haltbar bis, Zustand (B-Ware), Gewicht, Info. Neue Feldart Datum im Formular (EleLas leeres Datum 30.12.1899 erscheint leer).
- **Meldungen mit Namen statt Nummern**: Variante, Kiste, Fach und Fachbezeichnung erscheinen lesbar, z. B. „„47µF“ hat in Kiste „Allit Sorter 3“, Fach 16 (Elkos) schon einen Lagerplatz (#45)“. Ebenso die Journaltexte beim Umlagern („Umlagerung nach Kiste „…“, Fach …“). Die Nummer des Lagerplatzes bleibt dort, wo die KI sie zum Weiterarbeiten braucht.
- Nach Review: Der Formulardialog behält Eingaben, wenn während des Ausfüllens Auswahllisten nachgeladen werden (z. B. neuer Hersteller über „+“). Beim Ändern eines Lagerplatzes (Oberfläche, REST, KI) wird die Mindestmenge geprüft (Zahl ≥ 0, statt ungültige Werte stillschweigend zu löschen) und Textlängen gegen die EleLa-Spalten. Journaltexte beim Umlagern ohne Fachbezeichnung (Spalte Grund: 200 Zeichen). `update_storage_place` verweist zum Umlagern von Stückzahlen auf `transfer_stock`. Kisten-Handbuch heißt „Handbuch“.

### 2026-12-09 – Fachprüfung auch beim Ändern und Umlagern (PR `feat/fachpruefung`)

- **Lagerplatz ändern** (Oberfläche „⋯“, `PUT /api/stock/{id}`): Ändern sich Kiste oder Fach, wird abgelehnt, wenn die Variante dort schon einen Platz mit demselben Fach hat. Das Fach wird getrimmt gespeichert. Die Änderung sperrt wie das Anlegen erst die Variante, dann die Kiste. Andere Felder (Mindestmenge, Bemerkung …) und ein unverändertes Fach laufen wie bisher ohne Prüfung.
- **Umlagern**: Das Zielfach wird getrimmt verglichen und gespeichert. Umlagern auf denselben Platz wird abgelehnt (vorher entstand ein zweiter Platz mit demselben Fach). Ohne Zielfach geht die Menge auf den Platz ohne Fach in der Zielkiste, sonst auf den einzigen Platz dort; gibt es dort mehrere Plätze mit Fach, wird nach dem Zielfach gefragt (vorher: irgendeiner).
- Nach Review: Die Zielwahl beim Umlagern bezieht die Quelle mit ein. Liegt die Quelle selbst in der Zielkiste, wird ebenso nach dem Zielfach gefragt bzw. „derselbe Platz“ abgelehnt, statt die Menge in ein anderes Fach oder auf einen neuen Platz ohne Fach zu buchen. Doppelte Plätze aus EleLa (z. B. Fach „9“ und „9 “) lassen sich weiterhin durch Umlagern zusammenführen. Beim Ändern eines Lagerplatzes leert `kiste_id: ""` die Kiste wie `null`, eine Kommazahl als Fach wird als Text gespeichert. `transfer_stock` beschreibt die Zielwahl.

### 2026-12-09 – Projekte: Projektliste bleibt in ihrer Spalte (PR `fix/projekte-liste`)

- Wie zuvor die Kistenliste wuchs die Projektliste auf die Mindestbreite von Filterfeld und „Neues Projekt“ über ihre 300 px hinaus und überlappte die Stückliste. Die Spalte ist jetzt fest begrenzt, lange Projektnamen brechen um.

### 2026-12-09 – Lagerplatz anlegen ohne Buchung (PR `feat/lagerplatz-anlegen`)

- Neuer leerer Lagerplatz (Menge 0) für eine vorhandene Variante in einer Kiste, mit Fach und Mindestmenge, ohne Buchung und ohne Journalzeile. Bisher entstand ein Lagerplatz nur beim Einbuchen einer Menge oder beim Anlegen einer neuen Variante.
- Oberfläche: Bauteil → Lager → „Lagerplatz anlegen“. REST: `POST /api/stock/entries {variante_id, kiste_id, lagernr?, mengemin?}`. KI: Werkzeug `create_storage_place` (63 Werkzeuge).
- Abgelehnt, wenn die Variante in dieser Kiste schon einen Eintrag mit demselben Fach hat; Fach wird getrimmt und auf die Spaltenlänge geprüft.
- Nach Review: Bucht man über Variante + Kiste (ohne Lagereintrag) und hat die Variante in dieser Kiste mehrere Plätze, nimmt die Buchung den einzigen Platz ohne Fach, statt abzubrechen. `create_storage_place` nimmt ein Fach auch als Zahl an und lehnt eine nicht lesbare Mindestmenge ab, statt sie zu übergehen. Konfliktmeldungen erscheinen im Dialog statt hinter ihm. Offen (eigener PR): Dieselbe Fachprüfung beim Ändern eines Lagerplatzes und beim Umlagern.

### 2026-12-09 – Lager: Kistenliste bleibt in ihrer Spalte (PR `fix/lager-kistenliste`)

- Die Kistenliste wuchs auf die Mindestbreite von Filterfeld und „Neue Kiste“ über ihre 300 px hinaus; die Eintragszahlen ragten dadurch in den Bereich der Fächer, lange Kistennamen brachen nicht um. Die Spalte ist jetzt fest begrenzt, das Filterfeld schrumpft mit, Namen brechen um.

### 2026-12-09 – Bestellungen: Spalte „Anzahl“ statt doppeltem „VPE“ (PR `fix/bestellung-anzahl`)

- Deutsch: Die bestellte Anzahl (Packungen) heißt jetzt „Anzahl“ statt „VPE“; vorher trugen in der Bestellliste zwei Spalten die Überschrift „VPE“. Betrifft auch Bauteildetail sowie Bearbeiten- und Wareneingangsdialog. In der Übersicht („Unter Mindestmenge“) heißt die Spalte jetzt „Bestellt“ (offene Bestellungen in VPE). Französisch: „Nb cond.“ statt doppeltem „Cond.“.

### 2026-12-09 – Angebote und Bestellzeilen über die KI ändern (PR `feat/mcp-angebote-bestellungen`)

- `update_supplier_offer`: Bestellnummer, Preis je VPE, VPE, Staffel „ab“ und Bemerkung eines Lieferantenangebots ändern (`null`/leer löscht Bestellnummer oder Bemerkung).
- `delete_supplier_offer`: Angebot löschen; abgelehnt, solange eine nicht archivierte Bestellzeile es verwendet (Lieferant 1 oder 2). Dieselbe Prüfung gilt jetzt auch für `DELETE /api/suppliers/{id}` (Oberfläche), das vorher ohne Prüfung löschte.
- `update_order`: Menge (VPE), Status, Bestellnummer des Lieferanten (`Auftrag`, bündelt die Zeilen einer Bestellung), Bemerkung und Angebot (`supplier_offer_id`, eines der Variante; Bestellnummer, VPE, Preis und Rabatt werden wie beim Anlegen übernommen) einer Bestellzeile ändern; Summen (GPreis) werden neu berechnet. Nicht für archivierte Zeilen; die Menge nicht unter das schon Eingelagerte, das Angebot nicht mehr nach dem ersten Wareneingang.
- 62 Werkzeuge.
- Nach Review: Angebote werden beim Zuordnen zu einer Bestellzeile (auch beim Anlegen) gesperrt und beim Löschen exklusiv gesperrt, bevor die Prüfung läuft; so kann ein gleichzeitiges Löschen des Angebots selbst unter PostgreSQL/MySQL keine Bestellzeile ohne Angebot hinterlassen (das Löschen einer ganzen Variante oder eines Bauteils prüft Bestellzeilen weiterhin nicht). `update_order` lehnt Angebote ohne Preis und von gesperrten Lieferanten ab und passt bei schon eingelagerten Zeilen den Status an die neue Menge an (eingelagert/Teillieferung). `update_supplier_offer` zieht EleLas „Preis je Menge“ (EPreisM) mit dem neuen Preis nach.
- Nach zweitem Review: `create_order` nimmt unter MySQL mit manuellen IDs die ID-Sperre vor der Angebotssperre (keine Verklemmung mit dem Löschen von Varianten/Bauteilen). Wechselt `update_order` auf ein Angebot mit anderer VPE und ist keine Menge angegeben, bleibt die bestellte Stückzahl erhalten (auf ganze VPE aufgerundet). Mengenvergleiche mit Toleranz wie beim Wareneingang.

### 2026-12-09 – KiCad-Symbol und Footprints über die KI pflegen (PR `feat/cad-felder`)

- `create_variant`/`update_variant`: Parameter `symbol` = „Bibliothek:Symbol“ (z. B. `Regulator_Linear:AMS1117-5.0`), gespeichert wie in EleLa als `bauteilvariante.Library` + `LibraryRef`; `null`/leer löscht beides.
- `create_package`/`update_package`: Parameter `footprints` = Liste „Bibliothek:Footprint“, gespeichert als `gehause.LibraryRef` `{"F1": …, "F2": …}` (wie die CAD-Ansicht der Oberfläche). Die Footprints gelten für alle Varianten mit diesem Gehäuse; andere Schlüssel im JSON bleiben erhalten. Das 3D-Modell kommt aus der Footprint-Datei; ein abweichendes Modell für eine Variante: `link_cad_file`.
- Die Beschreibungen der Felder `library` an Variante und Gehäuse waren irreführend (an der Variante ist es die Symbolbibliothek, am Gehäuse wertet ElageR das Feld nicht als Footprint aus) und sind korrigiert.
- `add_supplier_offer`: Parameter `note` (EleLa `Bemerkung`), z. B. Shop-Name und Produkt-URL bei Marktplätzen wie AliExpress (der Marktplatz ist der Lieferant).
- BOM-Import: Eine Variante passt auch, wenn ihr Gehäuse den Footprint der BOM-Zeile in `LibraryRef` führt (mit oder ohne Bibliothek, Groß-/Kleinschreibung egal), z. B. `TO-252-3_TabPin2` ↔ Gehäuse „D-PACK“.
- Nach Review: Der BOM-Import funktioniert weiter mit älteren EleLa-Datenbanken ohne `gehause.LibraryRef`. Leere Footprint-Namen (`"Lib:"`) passen nie. `symbol` und `library` zusammen werden abgelehnt. `note` wird getrimmt und auf die Spaltenlänge geprüft. `footprints` nummeriert die Slots in Listenreihenfolge neu (F1, F2, …).

### 2026-12-09 – Version mit Git-Hash (PR `feat/version-git-hash`)

- Das Programm kennt seinen Bauzustand: Git-Commit (mit `-dirty` bei nicht eingecheckten Änderungen), Branch, Commit-Datum und Bauzeit (UTC). Ohne Git (Quelltext-Archiv) lassen sich `ELAGER_GIT_HASH`/`ELAGER_GIT_BRANCH` beim Bauen setzen.
- Anzeige: `elager --version` („0.1.0 (a1b2c3d4e5, development, gebaut …)“), `elager status` je Instanz, Einstellungen → Datenbank, `GET /api/info` (Feld `build`), MCP-`serverInfo`.
- KI-Werkzeug `version` (59 Werkzeuge mit `assign_positions`): Bauzustand und verbundene Datenbank, z. B. um zu prüfen, ob eine Funktion aus einem bestimmten Commit schon installiert ist.
- Nach Review: `build.rs` beobachtet nur Git-Dateien, die es gibt. Vorher galt das fehlende `.git/packed-refs` als geändert, und jeder Build (auch `--release`) übersetzte ElageR neu. Änderungen in `reference/` und `Cargo.lock` frischen die dirty-Kennung auf. Ein Quelltextbaum in einem fremden Git-Repository meldet nicht dessen Commit. Mit gesetztem `ELAGER_GIT_HASH` stammen Datum und dirty nicht aus Git. Fehlt der Hash, gibt es eine Bauwarnung. Variablen eines Git-Hooks (`GIT_DIR`, `GIT_INDEX_FILE`) werden ignoriert. MCP-`serverInfo.version` bleibt reines Semver.

### 2026-12-09 – Bauteile Projektpositionen zuweisen (PR `feat/bauteil-zuweisen`)

- **Stückliste**: Positionen ohne Bauteil haben in der Spalte „Bauteil im Lager“ die Schaltfläche **zuweisen …**, zugeordnete Positionen die Schaltfläche **Bauteil** zum Ändern. Der Dialog sucht ein Bauteil (vorbelegt mit dem Wert der Position) und zeigt seine Varianten; Varianten, deren Gehäuse zum KiCad-Footprint passt, stehen oben und sind markiert. **Zuordnung lösen** entfernt die Verknüpfung.
- **Summen-BOM**: Eine Zeile ohne Variante (gleicher Wert und Footprint) lässt sich mit **zuweisen …** auf einmal zuweisen, z. B. alle 10k-Widerstände.
- Bei eingefrorenen Projekten gibt es keine Schaltflächen; das Backend lehnt die Änderung ebenfalls ab.
- REST `POST /api/projects/{id}/assign` (`positions`, `variante_id`; `null` löst die Zuordnung), KI-Werkzeug `assign_positions` (58 Werkzeuge). Alles oder nichts: Fremde Positionen oder eine fehlende Variante ändern nichts.
- Beim Bearbeiten einer Position folgt `Bauteil_ID` immer der Variante; eine Variante, die es nicht gibt, wird abgelehnt (vorher still gespeichert).
- Nach Review: „zuweisen …“ erscheint auch bei Positionen, die beim Import nur ein Bauteil, aber keine Variante bekommen haben. Leert man die Variante beim Bearbeiten, wird auch das Bauteil geleert. Fremde Positionen werden vor einer Prüfung ihres Projekts abgelehnt. Das Löschen einer Variante sperrt sie jetzt exklusiv, bevor es ihre Verwendung zählt; vorher konnte eine gleichzeitige Zuweisung unter PostgreSQL und MySQL auf eine gerade gelöschte Variante zeigen. „Passt zum Footprint“ unterscheidet die Pinzahl („SOT 23“ passt nicht zu SOT-23-5). Eine späte Antwort beim Wechsel des Bauteils überschreibt die Auswahl nicht mehr.
- Nach zweitem Review: Auch das Löschen eines Bauteils sperrt dessen Varianten exklusiv, bevor es ihre Verwendung zählt (gleiche Lücke wie beim Löschen einer Variante). Unter MySQL mit manuellen IDs nehmen Positionsänderung und Zuweisung die ID-Sperre (`param`) vor der Variantensperre, wie Buchungen; so können sie sich nicht gegenseitig verklemmen. „Passt zum Footprint“ akzeptiert die übliche Pinzahl 3 (TO-220-3, SOT-23-3). Wird der Dialog geschlossen und wieder geöffnet, verwirft er Antworten aus dem vorherigen Dialog.
- Varianten ohne eigenen Namen erscheinen im Dialog mit Artikelnummer oder Bauteilname statt mit ihrer internen Nummer (z. B. „SN75176B · SO 08“ statt „#348“); Hersteller und Artikelnummer stehen daneben.

### 2026-12-08 – Gehäuse-Familien als Baum (PR `feat/gehaeuse-familien`)

- Gehäuse haben Familien, wie EleLa sie schon im Feld **Typ** führt: als Pfad mit „/“ (z. B. `IC/DIP` = Familie DIP unter IC). Kein Schemaeingriff, EleLa sieht dieselben Werte.
- Seite **Gehäuse**: Familienbaum links mit Anzahl (inkl. Unterfamilien), „Alle Gehäuse“ und „Ohne Familie“; Auswahl filtert die Liste inkl. Unterfamilien, Brotkrümel über der Liste. Neue Gehäuse übernehmen die gewählte Familie. Im Dialog heißt das Feld „Familie (Typ)“ und schlägt vorhandene Pfade vor.
- **Familie umbenennen …**: ändert den Typ aller Gehäuse der Familie und ihrer Unterfamilien; ein Pfad verschiebt sie (`DIP` → `IC/DIP`), leer entfernt die Familie. Schleifen (`IC` → `IC/x`) werden abgelehnt.
- Schreibweisen werden zusammengefasst: `ic / dip` und `IC/DIP` sind dieselbe Familie (Segmente getrimmt, Groß-/Kleinschreibung mit Umlauten).
- KI-Schnittstelle: `list_package_families` (Baum), `list_packages` mit `family` (inkl. Unterfamilien, `""` = ohne Familie), `rename_package_family`. REST: `GET /api/packages/families`, `GET /api/packages?family=`, `POST /api/packages/families/rename`.
- Familien zuweisen: Ankreuzfelder in der Gehäuseliste und „Familie zuweisen … (n)“ mit Pfad-Vorschlägen; eine neue Familie oder Unterfamilie entsteht einfach durch ihren Pfad (z. B. alle DIP-Gehäuse nach „Bedrahtet/DIP“). Gehäuse (auch mehrere angekreuzte) lassen sich auf eine Familie im Baum oder auf „Ohne Familie“ ziehen. KI: `set_package_family`, REST `POST /api/packages/family`.
- Die Gehäuseliste spiegelt den Baum: unter der gewählten Familie je Unterfamilie eine Gruppenzeile mit Anzahl, die Gehäuse eingerückt darunter (Reihenfolge wie im Baum, „Ohne Familie“ zuletzt). Ein Klick auf die Gruppenzeile wählt die Familie im Baum, ihr Ankreuzfeld markiert alle Gehäuse der Gruppe, und Gehäuse lassen sich auf eine Gruppenzeile ziehen.
- Nach Review: Ein Umbenennen ohne Änderung stempelt keine Gehäuse mehr (Änderungsdatum bleibt, 0 geändert); die Gehäuse werden während des Umbenennens gesperrt (PostgreSQL/MySQL). Entfernen der Familie und Zusammenführen mit einer vorhandenen fragen nach; das KI-Werkzeug ist als nicht umkehrbar markiert. Nach dem Umbenennen zeigt der Baum die Familie in seiner Schreibweise, markiert und mit aufgeklappten Eltern; nach dem Entfernen erscheint „Ohne Familie“. Schnelle Klicks durch die Familien zeigen immer die zuletzt gewählte; eine verschwundene Familie wird nicht weiter gefiltert. Die Liste scrollt neben dem stehenden Baum.
- Nach Fable-Review: Beim Wechsel zwischen Adressen, Gehäusen und Wissen filtert die Liste nicht mehr mit dem Suchbegriff der vorigen Seite. Entfernen und Verschieben einer Familie nennen in der Rückfrage alle Familien, mit denen Unterfamilien zusammengeführt würden, und sagen, dass Unterfamilien beim Entfernen eine Ebene nach oben rücken. Nach dem Umbenennen wird die Liste immer neu geladen. Der Baum klappt eine zugeklappte Familie nicht bei jedem Neuladen wieder auf.
- Nach zweitem Review: `set_package_family` nimmt ein doppelt genanntes Gehäuse einmal statt die ganze Zuweisung abzulehnen, und lehnt Einträge ab, die keine Gehäusenummer sind (vorher still übergangen).

### 2026-12-08 – Gehäuse, Bauteile und Varianten per KI pflegen, Bilder auch aus der Zwischenablage (PR `feat/mcp-gehaeuse-fotos`)

- KI-Schnittstelle: neue Werkzeuge `create_package` und `update_package` (Name, Typ, Normbezeichnung, Herstellerbezeichnung, Pins, Raster in mm, SMD, Bibliothek, Gewicht, Datenblatt, Info, Bemerkung, Hauptbild), `update_part` und `update_variant`. Nur übergebene Felder ändern sich; `null` oder ein leerer Text leert ein Feld, Name und Kategorie eines Bauteils lassen sich nicht leeren. Verweise (Kategorie, Gehäuse, Hersteller, Bild) werden geprüft („Gehäuse #999 nicht gefunden (Parameter package_id)“), Typen und Textlängen ebenso; Spalten, die ältere Schemata nicht haben, werden mit Meldung abgelehnt.
- `create_part` und `create_variant` nehmen dieselben Felder an wie die Update-Werkzeuge (u. a. `photo_id`, SMD-Kennzeichnung, EAN, Pinout).
- Bilder: `add_photo` speichert ein Bild (JPG, PNG, GIF oder BMP – was EleLa anzeigen kann, max. 10 MiB) zu Bauteil, Variante, Gehäuse, Kiste, Adresse, Projekt oder Kategorie, aus einer freigegebenen Datei (`path`), als Base64 (`data`, auch als `data:`-URL) oder aus der Zwischenablage der Desktop-Sitzung des Servers (`clipboard: true`). Das erste Bild wird Hauptbild (`Foto_ID`), `main: true` macht ein späteres dazu. `list_photos`, `set_photo` (Hauptbild setzen oder entfernen, auch ein Bild eines anderen Eintrags) und `delete_photo` (leert alle `Foto_ID`, die darauf zeigen). Gespeichert wird wie in EleLa (`foto.Tabelle` = `bauteil`, `bvari`, `gehause`, `kiste`, `adr`, `projekt`, `tree_Typ`; weitere Projektbilder hängen am Hauptbild).
- Oberfläche: Reiter **Bilder** im Bauteil (Bauteil und jede Variante) und Bilder im Gehäuse-Dialog. Hinzufügen per Dateiauswahl, Ziehen oder **Strg+V aus der Zwischenablage** (in einem Textfeld nur, wenn die Zwischenablage keinen Text enthält), auf HTTPS/localhost zusätzlich per Knopf „Aus Zwischenablage“. Formate, die EleLa nicht anzeigen kann (WebP, AVIF …), wandelt der Browser in PNG um. Hauptbild setzen, Bild löschen.
- REST: `GET`/`POST /api/photos/{kind}/{id}` (Liste, Hochladen der Bilddaten als Body), `PUT /api/photos/{kind}/{id}/main`, `DELETE /api/photos/{id}`.
- Zwischenablage des Servers: Linux `wl-paste` bzw. `xclip`, Windows PowerShell (ungetestet), macOS `pngpaste`. Läuft der Server ohne grafische Sitzung (z. B. als Systemdienst), meldet `add_photo` das und verweist auf Strg+V im Browser.
- Nach Review: Bilder folgen jetzt EleLas tatsächlicher Ablage (in der Demo-Datenbank geprüft): Das Hauptbild hat `ID_ID` leer, weitere Bilder zeigen mit `ID_ID` auf das Hauptbild – für alle Tabellen, nicht nur Projekte. Ein neues Hauptbild übernimmt die ganze Gruppe; wird das Hauptbild gelöscht, rückt das älteste weitere Bild nach. Vorher wurden ältere Projektbilder nach einem Hauptbildwechsel unsichtbar und blieben nach dem Löschen verwaist zurück. Auch die Bildliste im Bauteil liest weitere Bilder jetzt so (vorher über die Bauteil-ID).
- `set_photo` mit `null` lehnt ab, solange es weitere Bilder gibt; beim Löschen werden `Foto_ID`-Verweise über `crud::update` geändert (Änderungsdatum wie bei jeder Änderung).
- Pflichtfelder (Name und Kategorie des Bauteils, SMD und Status der Variante, Name des Gehäuses) lassen sich nicht leeren („Parameter name darf nicht leer sein“ statt SQL-Fehler); Zahlen müssen endlich sein (kein NaN/inf), ganze Zahlen im sicheren Bereich.
- `POST /mcp` nimmt bis 16 MiB an, damit `add_photo` mit `data` die vollen 10 MiB schafft (vorher brach HTTP bei etwa 1,5 MB ab).
- `clipboard: true` nur, wenn ElageR lokal läuft (`--bind` auf Loopback): Ein KI-Client im Netzwerk liest nicht die Zwischenablage am Server-Rechner. Unter Windows ohne aufblitzendes Konsolenfenster.
- Der Lese-Token in der URL öffnet nur Bilddaten (`/api/photos/{id}`), nicht die Bildlisten.
- Oberfläche: Nach dem Schließen des Gehäuse-Dialogs nimmt Strg+V keine Bilder mehr für dieses Gehäuse an; ein Einfügen in einen anderen offenen Dialog (z. B. Einbuchen) landet nicht in den Bildern. Die Rückfrage beim Löschen sagt, dass das Bild auch anderswo verschwindet.
- Nach Fable-Review: Bilder werden nie zwischen Einträgen geteilt. Wählt man ein Bild eines anderen Eintrags als Hauptbild (`set_photo`, `photo_id`), bekommt der Eintrag eine Kopie in seine eigene Gruppe. Vorher konnte ein Hauptbildwechsel bei einem Eintrag die Bilder eines anderen in dessen Gruppe ziehen. `photo_id` in `create_*`/`update_*` läuft über dieselbe Gruppenlogik wie `set_photo` (vorher blieben weitere Bilder unsichtbar zurück). Beim Löschen eines Bildes werden alle Tabellen mit `Foto_ID` berücksichtigt (z. B. auch Wissen, Bestellungen, Historie), nicht nur die Bild-Arten. `POST /mcp` prüft das Token, bevor es den Body liest.
- Bekannt, nicht Teil dieses PRs: Der Integrationstest `concurrent_starts_upgrade_once` schlägt selten fehl (Upgrade-Marker, auch ohne diese Änderungen); der Typ von `foto.Bild` unter MySQL (BLOB = 64 KiB?) ist ungeprüft.
- Nach zweitem Review: `create_*`/`update_*` mit `photo_id` prüfen die Bildänderung, bevor sie Felder schreiben – eine abgelehnte Bildänderung lässt den Datensatz unverändert. Scheitert das Bild nach einem Anlegen, nennt der Fehler die neue Nummer. Ein Hauptbild, das sein Datensatz abgegeben hat und das niemand mehr nutzt, wird beim erneuten Zuweisen wieder übernommen statt kopiert.

### 2026-12-08 – KI steuert die Oberfläche über WebSocket, HTTPS/WSS (PR `feat/ki-fernsteuerung`)

- **Fernsteuerung:** Jeder offene Browser-Tab hält einen WebSocket zur Instanz (`/api/ui/ws`, unter HTTPS `wss://`; Token in der ersten Nachricht, nicht in der URL) und meldet Seite, geöffneten Datensatz, Titel und ob er sichtbar ist. Neue MCP-Werkzeuge:
  - `ui_status`: verbundene Tabs, zuletzt benutzter zuerst.
  - `ui_navigate`: Seite zeigen, optional mit Datensatz.
  - `ui_open`: Bauteil, Projekt, Kiste oder Adresse öffnen.
  - `ui_search`: Text in die globale Suche tippen und die Treffer zeigen.
  - `ui_notify`: Meldung „KI: …“ anzeigen.
  
  Ziel ist standardmäßig der zuletzt benutzte sichtbare Tab, sonst der mit `client_id` angegebene. Die Werkzeuge ändern keine Daten. Eine Seite mit ungespeicherten Eingaben verlässt die KI nicht; sie bekommt den Grund als Fehler. Antwortet ein Tab nicht binnen 10 s oder wird er geschlossen, meldet das Werkzeug das.
- **Anzeige und Schalter:** Im Kopf erscheint „KI verbunden“, während die KI etwas tut „KI steuert“. In den Einstellungen (Allgemein) lässt sich „KI darf diese Oberfläche steuern“ je Browser abschalten.
- **MCP über WebSocket:** `/mcp/ws` (`wss://` mit TLS), eine JSON-RPC-Nachricht oder ein Batch je Textrahmen, Token als `Authorization: Bearer` der Upgrade-Anfrage.
- **Absicherung:** Beide WebSockets prüfen die Herkunft (fremde Webseiten werden abgelehnt). Im Netzwerk (nicht Loopback) sind WebSockets und `ui_*`-Werkzeuge nur mit eingestelltem Token nutzbar. Nachrichten eines Tabs sind auf 64 KB begrenzt, und ein Tab kann nur Befehle beantworten, die er selbst bekommen hat.
- **HTTPS/WSS:** `--tls-cert`/`--tls-key` (PEM, auch `[Server] TlsCert`/`TlsKey` in der ElageR.ini, `ELAGER_TLS_CERT`/`ELAGER_TLS_KEY`) schalten den Server auf HTTPS (rustls). Handshakes laufen parallel und mit Zeitlimit. URLs und Startmeldungen zeigen `https://`. Die Prüfung „läuft ElageR schon auf dem Port?“ erkennt auch eine Instanz mit TLS. Ohne TLS im Netz warnt ElageR beim Start, ohne Token zusätzlich, dass die Fernsteuerung gesperrt ist.
- Man-Seiten (5 Sprachen) und README beschreiben WebSocket, Fernsteuerung und TLS.
- Nach Review:
  - Nach einer Suche der KI lässt sich wieder selbst ins Suchfeld tippen (vorher setzte jeder Tastendruck den Text der KI zurück).
  - Ziel ohne `client_id` ist nur noch ein gerade sichtbarer Tab (sonst der zuletzt sichtbare); ein Hintergrund-Tab, der sich nach einem Neustart zuletzt verbindet, wird nicht mehr gewählt.
  - Alle `ui_*`-Werkzeuge nehmen `user`: dann nur Tabs dieses Benutzers. Wer das Token hat, gilt als vertrauenswürdig; jeder kann die Fernsteuerung für seinen Browser abschalten.
  - TLS: höchstens 8 gleichzeitige Handshakes je Adresse (zusammen 256), Zeitlimit 5 s. Ein Client, der Verbindungen offen hält, sperrt die anderen nicht mehr aus.
  - Begrenzt sind außerdem 64 Tabs und 32 wartende Befehle je Tab. Ping-Rahmen vor dem `hello` werden übersprungen.
  - Die Verbindung wird erst aufgebaut, wenn die Token-Eingabe ruht, nicht bei jedem Tastendruck.
- Nach Fable-Review:
  - **Sicherheit:** `/mcp/ws` lehnt jede Anfrage mit `Origin`-Kopf ab, denn KI-Clients senden keinen, Browser immer. Vorher bekam jede Webseite auf einem Loopback-Ursprung (z. B. ein anderer lokaler Dienst) Schreibzugriff über MCP. `/api/ui/ws` verlangt, dass `Origin` genau dem `Host` entspricht.
  - Der Server sendet alle 25 s einen Ping. Ein Tab, von dem 60 s nichts kommt, wird abgemeldet. Jede Sendung an einen Tab hat ein Zeitlimit von 10 s.
  - Die KI wechselt weder Seite noch Suche, während ein Dialog offen ist oder der Benutzer in einem Feld tippt; sie bekommt den Grund als Fehler.
  - Ablehnungen tragen einen Code. Nur bei falschem Token oder fehlendem Token im Netzwerk hört der Tab auf, neu zu verbinden; sonst (z. B. zu viele Tabs) versucht er es mit wachsendem Abstand wieder.
  - TLS: Die Grenze je Adresse gilt bei IPv6 für das ganze /64-Netz.
  - Ein abgebrochener Werkzeugaufruf hinterlässt keinen wartenden Befehl mehr.
  - Der Vite-Entwicklungsserver leitet auch den WebSocket `/api/ui/ws` weiter.
  - Ohne Angabe steuert die KI nur Tabs des Benutzers, für den sie arbeitet: `--user` des MCP-Clients, sonst der Benutzer der Instanz. `user` wählt einen anderen Benutzer, `"*"` jeden, `client_id` genau einen Tab. Findet sie keinen Tab, nennt der Fehler die verbundenen Benutzer. `ui_status` zeigt weiter alle Tabs.
  - Was ein Tab meldet (Zustand und Antworten), erreicht die KI nur noch als bekannte Felder (Seite, Datensatz, Pfad, Titel, sichtbar …) mit kurzen Texten ohne Steuerzeichen. Ein gefälschter Tab kann keine beliebigen Texte mehr in den Kontext der KI schieben. Auch die Fehlermeldung eines Tabs ist auf eine Zeile mit 200 Zeichen gekürzt; Suchparameter der Seite kommen als kurze Textpaare an.

### 2026-12-08 – Typ-Baum aus EleLa, Typ beim Anlegen Pflicht (PR `fix/typbaum`)

- Fehler: Eine mit `elager new-db` angelegte Datenbank hatte keinen Typ-Baum (`tree_typ` leer). Da `bauteil.tree_typ_ID` NOT NULL ist, scheiterte jedes neue Bauteil mit einer Datenbank-Ausnahme.
- `new-db` übernimmt jetzt den Typ-Baum aus EleLa (100 Kategorien: Batterie, Diode, IC, Kondensator, Transistor …, mit Original-IDs und GUIDs; Quelle `reference/elela_v4_tree_typ.sql`).
- Neues Bauteil (REST und KI-Werkzeug `create_part`): Ohne Typ meldet ElageR „Typ (tree_typ_id) fehlt – jedes Bauteil braucht einen Typ aus dem Typ-Baum“. Ein unbekannter Typ wird mit eigener Meldung abgelehnt. Ein Bearbeiten darf den Typ nicht leeren.
- Pflicht-Auswahlfelder starten mit „Bitte wählen“ statt still den ersten Eintrag vorzubelegen; der Browser verlangt eine Auswahl. Neben der Kategorie legt „+“ einen neuen Typ an (unter dem gewählten Typ oder oben) und wählt ihn aus.
- docs/DATENMODELL.md: `bauteil.tree_typ_ID` als NOT NULL dokumentiert.
- Neue Seite **Kategorien** im Menü: Typ-Baum mit Filter und Bauteilzahl. Rechts die Details zum gewählten Typ: Pfad, Bauteile direkt und mit Unterkategorien, Unterkategorien. Dort lassen sich Kategorien anlegen (oben oder darunter), umbenennen, verschieben und löschen. Gelöscht wird nur, wenn kein Bauteil und keine Unterkategorie mehr darauf verweist. „Bauteile anzeigen“ öffnet die Bauteilliste, gefiltert auf diesen Typ (`#/parts?typ=<id>`).
- Kategorien, Adressen und Kisten lassen sich nicht unter sich selbst oder einen eigenen Untereintrag verschieben; ein unbekannter übergeordneter Eintrag wird abgelehnt.
- Dialoge setzen den Fokus beim Öffnen ins erste Textfeld statt auf den Schließen-Knopf. Kontrollkästchen und Dateiauswahl bekommen ihn nie, damit Leertaste oder Enter nichts auslösen. Auf Touch-Geräten wird gar nicht fokussiert, damit die Tastatur nicht aufspringt.
- Nach Review: Der Platzhalter „bitte wählen“ ist jetzt sichtbar (vorher war das Feld leer). `#/parts?typ=` und `#/addresses/<id>` ändern die Adresse so, dass die Sperre gegen ungespeicherte Änderungen den Stand kennt. Die Baumtiefe beim Verschieben ist auf die angezeigten 32 Ebenen begrenzt. `create_part` nennt `type_id` als Pflicht.
- Nach Fable-Review: Typ und übergeordneter Eintrag werden beim Prüfen gesperrt (PostgreSQL/MySQL): Sie können nicht gelöscht werden, bevor das Bauteil bzw. der Eintrag gespeichert ist, und zwei gegenläufige Verschiebungen bilden keinen Kreis. Übergeordneter Eintrag und Typ müssen ganze Zahlen sein und werden so gespeichert, wie sie geprüft wurden. Kategorien: Beim Filtern sind alle Treffer aufgeklappt; eine gewählte Kategorie (Brotkrümel, Unterkategorie, neu angelegt, `#/parts?typ=`) wird im Baum aufgeklappt sichtbar; Fehler erscheinen im Dialog statt hinter ihm.
- Nach zweitem Review: Beim Verschieben (Typ, Adresse, Kiste) wird auch der direkte neue Elterneintrag exklusiv gesperrt. Auf PostgreSQL konnten zwei gegenläufige Kisten-Verschiebungen sonst beide durchgehen und einen Kreis bilden.

### 2026-12-08 – Projektbaum: Projekte unter Elternprojekten ordnen (PR `feat/projekt-baum`)

- Die Projektliste zeigt den EleLa-Projektbaum (`projekt.ID_ID`): auf- und zuklappbar, beliebig tief, z. B. alle ESP32-Platinen unter „ESP32“. Geöffnete Knoten merkt sich der Browser; der Weg zum gewählten Projekt wird aufgeklappt. Mit Suchbegriff erscheint die Liste flach.
- Projektansicht: Pfad der Elternprojekte (verlinkt), Liste der Unterprojekte, „Neues Unterprojekt“ und „Verschieben“. Das Projektformular hat das Feld „Übergeordnetes Projekt“.
- Verschieben ordnet nur und geht daher auch bei eingefrorenen Projekten (EleLa: Strg + Drag & Drop im Baum). Abgelehnt werden das Projekt selbst und seine Unterprojekte als Ziel (kein Kreis), Versionskopien und Ziele aus dem anderen Baum (EleLa trennt Projekte und Geräte über `Typ`).
- KI-Schnittstelle: neues Werkzeug `move_project`; `get_project` liefert Pfad (`pfad`) und Unterprojekte (`kinder`), `list_projects` das Elternprojekt (`id_id`).
- Nach Fable-Review: Die Projektansicht hängt nicht mehr, wenn ein Projekt in einem Elternkreis steckt (EleLa-Daten). „Neues Unterprojekt“ unter einem Gerät legt ein Gerät an (Typ vom Elternprojekt). Verschieben sperrt die Elternkette, sodass zwei gegenläufige Verschiebungen auf PostgreSQL/MySQL keinen Kreis bilden. Versionsstände wandern mit ihrem Projekt mit. `id_id` 0 heißt oberste Ebene wie in EleLa, ungültige Werte werden abgelehnt statt still nach oben zu verschieben; der Typ eines Projekts lässt sich hier nicht ändern.
- Nach zweitem Review: Das übergeordnete Projekt muss eine ganze Zahl sein (2.7 wurde vorher als 2 genommen).

### 2026-12-08 – Projektrevisionen mit Git-Tags (PR `feat/projekt-revisionen`)

- Neuer Reiter **Revisionen** im Projekt: Versionen mit Status, Datum, Bearbeiter, Git-Tag und Commit; Stückliste jedes freigegebenen Stands; die Dateien einer Revision als ZIP (`git archive` des Tags).
- **Revision freigeben**: verlangt einen sauberen Arbeitsbaum im Projektordner, setzt den annotierten Tag `v<Version>-<Revision>` (z. B. `v1.0-A`), legt die EleLa-Version (`projektversion`) an und friert Projekt und Stückliste ein. Scheitert der Datenbankschritt, wird der Tag wieder entfernt. Projekte ohne Projektordner werden ohne Tag eingefroren.
- **Neue Revision beginnen** macht ein eingefrorenes Projekt wieder bearbeitbar (EleLa „Version ändern“); der freigegebene Stand bleibt erhalten.
- **Repository anlegen**: `git init` im Projektordner mit KiCad-`.gitignore` (Sperr-, Backup- und lokale Zustandsdateien) und erstem Commit. Ordner, die schon in einem Repository liegen, werden abgelehnt; Revisionen brauchen ein eigenes Repository je Projekt.
- EleLa-kompatible Versionierung: Ändern und Löschen von Positionen nach einer Freigabe kopiert die versionierte Zeile (Copy-on-Write), gelöschte versionierte Positionen werden nur markiert. Eingefrorene Projekte lehnen Änderungen am Projekt, an Positionen und den Stücklisten-Import ab (HTTP 409).
- Fehlerbehebung: Projektliste, Stückliste, Bedarfsrechnung, Summenstückliste, Fertigung und „verwendet in Projekten“ zählten in EleLa versionierte Projekte doppelt (Versionskopien von Projekt und Positionen sowie gelöschte Positionen). Sie zeigen jetzt nur den aktuellen Stand.
- KI-Schnittstelle: neue Werkzeuge `project_revisions` (mit `version_id`: Stückliste dieser Version), `release_project_revision`, `start_new_revision`, `init_project_repo`.
- git läuft als externes Programm (`ELAGER_GIT` überschreibt den Pfad) ohne Hooks und Dateisystem-Monitor; ohne eingerichtete Git-Identität werden Benutzer und Rechner von ElageR als Autor verwendet. Tags werden nicht gepusht.
- Nach Review: Repositories, deren eigene Konfiguration Git-Filter (clean/smudge/process) definiert oder deren `.git` woanders liegt, werden abgelehnt – sonst könnte ein beschreibbarer Projektordner ElageR Programme ausführen lassen. Hooks sind über `core.hooksPath=/dev/null` (Windows `NUL`) abgeschaltet statt über einen Ordner im gemeinsamen Temp-Verzeichnis.
- Nach Fable-Review:
  - **Datenverlust:** „Repository anlegen“ verweigert einen Ordner, in dem schon `.git` liegt, das Git nicht als Repository erkennt (beschädigt, halb synchronisiert). Vorher konnte ein Fehler beim ersten Commit das vorhandene `.git` samt Geschichte löschen.
  - **Sicherheit:** `git status` steigt nicht mehr in verschachtelte Repositories und Submodule ab (`--ignore-submodules=all`, `diff.ignoreSubmodules=all`, `submodule.recurse=false`). Dort definierte Git-Filter konnten sonst beim Öffnen der Projektseite Programme starten.
  - Eine schreibgeschützte Instanz (`--readonly`) legt weder Repository noch Tag an.
  - Die Version darf mit führendem `v` höchstens 30 Zeichen haben (so lang ist die Spalte).
  - Gleichzeitige Abrufe desselben Revisionsstands (Doppelklick) stören sich nicht mehr; eine fertige Kopie bleibt bestehen.
- Nach zweitem Review: Revisionsstände werden nacheinander aufgebaut; eine fertige, vielleicht in KiCad geöffnete Kopie wird nicht mehr ersetzt. Ein abgebrochener Aufbau hinterlässt keinen Temp-Ordner.
- Das Revisions-ZIP lässt dieselben Dateien weg, die ElageR nie ausliefert (versteckte Ordner wie `.ssh/`, `.env`, `*.ini`, `*.sq3`, `*.db`, `*.pem` …); die Standard-`.gitignore` schließt sie aus. Ein ganzer freigegebener Dokumentordner wird nie zum Repository.
- „Ohne Git-Tag einfrieren“ (MCP: `without_tag`), wenn der Projektordner nicht erreichbar oder kein Repository ist. Freigeben stempelt die eingefrorenen Positionen (`IDGUIDT`/`AendDatum`) wie jede Änderung. Speichern einer unveränderten Position legt keine Versionskopie an. Ein abgebrochenes „Repository anlegen“ hinterlässt kein halbes Repository. Tags in SHA-256-Repositories werden richtig gelesen.
- Globale Suche und Übersicht zählen Versionskopien von Projekten nicht mehr mit.
- Auswahl **Version** in der Projektansicht (Tag = Version): „In KiCad öffnen“, 3D-Ansicht, Gerber und Projektordner zeigen wahlweise den Arbeitsstand oder eine freigegebene Version. Deren Dateien entpackt ElageR einmal je Commit schreibgeschützt in seinen Cache (`~/.cache/elager/revisions`, aus dem Tag per `git archive`, ohne gesperrte Dateien); das Repository bleibt unberührt. KI-Schnittstelle: `project_files` mit `version_id`.

### 2026-12-07 – Adressverwaltung: Lieferanten, Hersteller und Kunden anlegen und bearbeiten (PR `feat/adressverwaltung`)

- Seite **Adressen**: Liste mit Suche und Rollenfilter (Lieferanten, Hersteller, Kunden, alle), Spalten Name, Firma, Ort, Land, Rollen, Telefon, E-Mail, Website. Eigener Dialog zum Anlegen und Bearbeiten mit allen Feldern (u. a. Telefon 2, Mobil, Fax, E-Mail 2, USt-IdNr., Rabatt, Bewertung, Gesperrt). Gesendet werden nur geänderte Felder. Neue Adressen übernehmen die Rolle des gewählten Filters.
- Löschen mit Rückfrage; wird die Adresse noch verwendet, zeigt der Dialog den Grund (z. B. „Wird noch verwendet: 3 Lieferantenangebote“). Treffer der globalen Suche öffnen die Adresse direkt.
- „+“ neben der Auswahl von Lieferant (Angebot), Hersteller (Variante) und Kunde (Projekt) legt eine neue Adresse an und wählt sie gleich aus.
- Zugangsdaten und Bankverbindung (`Login`, `Passwort`, `WLanPasswort`, `Bank`, `BLZ`, `Konto`, `SWIFT`, `IBAN`) liefert ElageR nicht mehr aus (auch nicht über `/api/t/adr/{id}`) und ändert sie nie; sie bleiben Sache von EleLa.
- Doppelte Namen (je übergeordneter Adresse, wie EleLas Index) werden mit klarer Meldung abgelehnt.
- KI-Schnittstelle: neue Werkzeuge `create_address` und `update_address` (Rollen als Wahrheitswerte, nur übergebene Felder ändern sich); bei `--ai-readonly`/`--readonly` gesperrt.
- Dialoge mit Auswahlfeld und mehrere Dialoge auf einer Seite haben jetzt je ein eigenes Formular (vorher teilten sie sich eine ID).
- Nach Review: Löschen prüft alle EleLa-Verweise – Adressen zusätzlich auf Lieferant 2 in Bestellungen, Unteradressen, Historie, Kostenvoranschläge, offene Punkte, Einzelgeräte (je auch als Kontakt) und eigene Fotos; Kisten auf Unterkisten, Projekte (auch Bestückungskiste) und Einzelgeräte. Fehlt eine Tabelle oder Spalte (ältere Schemata), wird sie übersprungen. Meldung mit Singular/Plural („1 Lieferantenangebot“).
- Namen werden getrimmt gespeichert; die Prüfung auf doppelte Namen vergleicht Groß-/Kleinschreibung auch bei Umlauten (MÜLLER = müller) und greift auch, wenn nur die übergeordnete Adresse wechselt.
- Formulare senden unveränderte Felder nicht mehr: leere Rollen-Flags (NULL) und andere EleLa-Werte bleiben, wie sie sind; neue Adressen setzen nur die gewählten Rollen. Über „+“ angelegte Adressen behalten die Rolle der Auswahl (Häkchen gesperrt). Abgelehntes Speichern erzeugt keinen Konsolenfehler mehr.
- `create_address`/`update_address` nehmen Zahlen für Textfelder (PLZ) und 1/0 für Rollen an, lehnen falsche Typen mit deutscher Meldung ab, `null` leert Rabatt und Bewertung; nicht angegebene Rollen bleiben leer.
- Nach zweitem Review: Lehnt die Datenbank einen Namen an einem eindeutigen Index ab (gleichzeitiges Speichern, MySQL-Kollation mit „Muller“ = „Müller“; PostgreSQL 23505, MySQL 1062, SQLite), meldet ElageR „'…' existiert bereits“ (HTTP 409) statt des rohen Datenbankfehlers.
- Textlängen werden gegen die Spaltenlängen des angebundenen Schemas geprüft (`VARCHAR(n)`, z. B. E-Mail 50, Bezeichnung 100): REST meldet „Feld EMail: höchstens 50 Zeichen“, die KI-Werkzeuge „Parameter email: höchstens 50 Zeichen“, der Adressdialog nimmt nicht mehr Zeichen an. Vorher lieferten PostgreSQL/MySQL einen englischen Fehler, SQLite speicherte die überlangen Werte.
- Kategorien (`tree_typ`) werden wie Adressen je übergeordneter Kategorie auf doppelte Namen geprüft (EleLa-Index `(ID_ID, Bezeichnung)`).
- Löschen über die Stammdaten-Endpunkte sperrt die Zeile vor der Verweisprüfung (`FOR UPDATE`); eine unbekannte ID meldet „… nicht gefunden“. Schreibpfade, die die Zeile ebenfalls sperren (neue Lagereinträge in einer Kiste, PR `fix/buchung-mutex`), können so keinen Verweis mehr zwischen Prüfung und Löschen anlegen. Neue Lieferantenangebote oder Bestellungen sperren die Adresse noch nicht. Test nach dem Merge auf `fix/buchung-mutex`: Löschen einer Kiste gegen Umlagern und Buchung per Variante in diese Kiste (SQLite und PostgreSQL, je mit einer und zwei Verbindungen); ohne `FOR UPDATE` bleiben auf PostgreSQL Lagereinträge mit gelöschter Kiste zurück (Mutationsprobe).
- Bestellnummer im Lieferantenangebot verlinkt wie in EleLa: `<BESTELLNR>` in der Web-Adresse des Lieferanten wird durch die (URL-kodierte) Bestellnummer ersetzt; Adressen ohne Schema bekommen `https://`, andere Schemata (`javascript:` …) werden nicht verlinkt.
- Formulare: Eine Neuanlage sendet auch ihre Vorbelegungen (z. B. Menge 1), nicht aber Häkchen, die niemand vorbelegt oder gesetzt hat; jedes Formular bekommt seine ID über `$props.id()`.

### 2026-12-07 – Gleichzeitige Buchungen verlieren keine Menge mehr (PR `fix/buchung-mutex`)

- Fehler (PostgreSQL, MySQL/MariaDB): Zwei gleichzeitige Buchungen auf denselben Lagereintrag (zwei Browser, MCP und Web) lasen beide den alten Bestand und überschrieben sich; eine Buchung ging verloren, oder sie scheiterte an einer doppelten Journal-ID. Ein Wareneingang derselben Bestellposition konnte doppelt gebucht werden, eine Buchung per Variante zwei Lagereinträge anlegen. Unter SQLite war der Fehler nicht nachweisbar, weil Schreibtransaktionen schon mit `BEGIN IMMEDIATE` laufen.
- Die Datenbank sperrt jetzt selbst: Buchungstransaktionen lesen jede Zeile, die sie ändern, sperrend (PostgreSQL `FOR NO KEY UPDATE`, damit Fremdschlüssel-Prüfungen nicht blockieren; MySQL `FOR UPDATE`). Feste Reihenfolge: (MySQL: `param`) → Bestellposition → Bauteil → Varianten → Lagereinträge (je aufsteigend nach ID) → Zielkiste → ID-Sperren. Eine Buchung auf einen Lagereintrag sperrt erst dessen Variante. Umlagern und Produktion sperren alle beteiligten Varianten und Lagereinträge vorab; neue Lagereinträge entstehen nur unter der Sperre ihrer Variante. Bestandsprüfungen (Löschen, Produktion, Einkaufspreis) rechnen mit den gesperrten Zeilen. Das schützt gegen eine zweite ElageR-Instanz und andere Rechner sowie gegen Programme, die dieselben Zeilen ebenfalls sperren. Ob EleLa sperrt, ist ungeprüft.
- MySQL/MariaDB: Alle Schreibtransaktionen laufen mit READ COMMITTED statt REPEATABLE READ, damit sie nach dem Sperren den aktuellen Stand lesen; sonst konnte `MAX(ID)+1` nach einer vorherigen Lesung (Namensprüfung) einen veralteten Stand sehen und eine doppelte ID erzeugen. **Hinweis:** Bei eingeschaltetem Binärlog muss `binlog_format` auf ROW oder MIXED stehen (Standard bei MariaDB und MySQL ab 5.7.7); mit STATEMENT lehnt der Server jeden Schreibzugriff mit Fehler 1665 ab, ElageR meldet das dann mit diesem Hinweis. Gegen MySQL ist nichts getestet.
- Neue IDs ohne automatische ID-Vergabe (`MAX(ID)+1`): PostgreSQL serialisiert sie mit `pg_advisory_xact_lock` je Tabelle (in der Reihenfolge `bauteilvariante` → `bauteilkiste` → `bauteilbewegung`; Umlagern legt deshalb den Zielplatz vor der Entnahme an), MySQL mit einer Zeilensperre auf `param` (DB-Version), die mit Commit oder Rollback endet. Buchungen nehmen sie gleich nach `BEGIN` (vor allen Zeilensperren), damit sie nicht mit Stammdaten-Schreibern über Kreuz warten, die `param` erst beim Einfügen sperren. Fehlt die Zeile `ParNr = 1`, verweigert ElageR das Einfügen mit Meldung, statt ungeschützt eine ID zu vergeben. Beides serialisiert nur ElageR-Instanzen untereinander. SQLite bleibt unverändert.
- Zusätzlich reiht eine prozessinterne Sperre (Mutex, `Db::begin_stock`) die Buchungen einer Instanz nacheinander ein, statt sie auf Datenbanksperren warten zu lassen. Sie gilt für Buchen, Inventur, Umlagern, Wareneingang, Produktion, Neuanlage einer Variante mit Bestand sowie das Löschen von Bauteil und Variante. Eine Buchung ohne diese Sperre wird mit einem internen Fehler abgewiesen.
- Zeitgrenzen und Meldungen: Nach 30 s Warten auf die Sperre, bei Sperr-Timeout (15 s: PostgreSQL `lock_timeout`, MySQL `innodb_lock_wait_timeout`, SQLite Busy-Timeout) und bei Deadlock meldet ElageR „Lager ist gerade durch eine andere Buchung belegt – bitte erneut versuchen“ (HTTP 409). Nach einem Deadlock wird die Buchung vorher bis zu zweimal wiederholt.
- Wareneingang auf einen Lagereintrag einer anderen Variante wird abgewiesen.
- Löschen eines Bauteils sperrt zuerst das Bauteil, Neuanlage einer Variante ebenfalls: Eine gleichzeitig (in einem anderen Prozess) angelegte Variante blieb sonst ohne Bauteil zurück.
- Neue Lagereinträge (Buchung per Variante mit Kiste, Umlagern, Neuanlage einer Variante mit Kiste) prüfen, ob die Zielkiste existiert („Kiste #… nicht gefunden“), und halten sie bis zum Commit fest (PostgreSQL `FOR KEY SHARE`, MySQL `LOCK IN SHARE MODE`). Das Löschen der Kiste sperrt sie vor der Verweisprüfung exklusiv; diese Hälfte liegt in PR `feat/adressverwaltung`, das `generic_delete` umbaut.
- CAD-Dateien (aus PR `feat/variante-cad-dateien`): Das Zuordnen einer CAD-Datei sperrt die Variante wie Löschen von Variante und Bauteil (PostgreSQL `FOR NO KEY UPDATE`, MySQL `FOR UPDATE`). Vorher konnte eine Zuordnung, die während des Löschens der Variante gespeichert wurde, ohne Variante in `elager_cad` zurückbleiben (auf PostgreSQL mit Mutationsprobe nachgewiesen).
- Lagereintrag bearbeiten (`PUT /api/stock/{id}`): Variante und Bauteil lassen sich nicht mehr ändern (das umging die Buchungssperre); eine neue Kiste muss existieren.
- Umlagern von einem Lagereintrag ohne Variante (Altdaten) meldet „Lagereintrag #… hat keine Variante“ statt dauerhaft „Lager ist gerade belegt“.
- Sperr-Timeout und Deadlock außerhalb von Buchungen (z. B. MySQL 1213/1205 beim Anlegen einer Bestellung oder beim Speichern von Stammdaten) melden REST und MCP als „Datensatz ist gerade durch eine andere Änderung gesperrt – bitte erneut versuchen“ (HTTP 409) statt mit dem rohen Datenbanktext.
- Tests (SQLite, optional PostgreSQL über `ELAGER_TEST_PG_URL`; je mit einer und zwei Datenbankverbindungen): parallele Buchungen auf einen und auf zwei Lagereinträge, Wareneingänge derselben Bestellposition, Buchungen per Variante ohne Lagereintrag, Umlagern in Gegenrichtung, Produktion gegen Umlagern, Löschen einer Variante gegen Buchungen, Umlagern mit neuem Ziel gegen Neuanlage per Variante, Löschen eines Bauteils gegen Neuanlage von Varianten (auf PostgreSQL mit zwei Verbindungen per Mutationsprobe geprüft: ohne Bauteilsperre bleiben verwaiste Varianten zurück), Zuordnen von CAD-Dateien gegen Löschen der Variante (nur mit `elager_cad`). Dazu Abweisungen beim Bearbeiten von Lagereinträgen und bei fehlender Zielkiste. Auf PostgreSQL zusätzlich mit vorübergehend angelegten Fremdschlüsseln sowie Erkennung von Sperr-Timeout und Deadlock. Geprüft werden Endbestand, lückenloses Journal `bauteilbewegung`, genau ein Lagereintrag, keine doppelten IDs und kein Deadlock.

### 2026-12-07 – Nur eine ElageR-Instanz je Datenbank und je Port (PR `feat/einzelinstanz`)

- **Eine Instanz pro Datenbank und pro Port** auf diesem Rechner. Andere Datenbanken auf anderen Ports bleiben unberührt: Neben einer Instanz auf PostgreSQL (Port 8484) startet z. B. eine zweite auf einer Test-SQLite (Port 8490) ganz normal. Geprüft wird über den IPC-Kanal (unten) und die zugehörigen `flock`-Sperren im Zustandsordner. Eine SQLite-Datei wird zusätzlich nach Gerät und Inode gesperrt (Sperrdatei in `~/.local/state/elager/locks`, neben der Datenbank wird nichts angelegt). Dadurch zählt jede Schreibweise desselben Pfads und auch ein anderer Laufzeitordner. Ein zweiter Prozess bricht mit deutscher Meldung ab, die die laufende Instanz nennt. `db install`/`uninstall` und eine Standalone-MCP-Instanz prüfen genauso.
- **Versionsschutz der ElageR-Erweiterung** (gilt für `serve`, Standalone-MCP sowie `db install`/`uninstall`, nicht für `db info`/`db ddl`):
  - Ist die Erweiterung in der Datenbank neuer, als das Programm kennt (`elager_meta.ddl_version`), bricht ElageR ab. Beispiel: „Die Datenbank hat ElageR-Schema v3 (zuletzt aktualisiert von ElageR 0.9.0), diese ElageR-Version (0.8.0) kennt nur bis v2 – bitte ElageR aktualisieren.“
  - Ein älteres ElageR startet so auf einer neueren Erweiterung nicht und „repariert“ nichts daran.
  - Die Programmversion, die zuletzt installiert oder aktualisiert hat, steht in `elager_meta` (`name = 'elager_version'`).
  - Geprüft wird nur beim Start. Ein schon laufendes älteres ElageR merkt ein späteres Upgrade durch ein neueres nicht.
- **Upgrade-Marker** in der Hilfstabelle `elager_temp`:
  - Vor Installation oder Upgrade legt ElageR dort die Spalte `upgrade_v<Ziel>_<Rechner>_<ID>_<PID>` an, vor dem Entfernen `uninstall_v0_…`. Die Anweisung läuft für sich und ist sofort für alle sichtbar. Der Rechnername ist auf 20 Zeichen gekürzt. Die ID (8 Hex-Zeichen) benennt den PID-Raum, in dem die PID gilt. Sie ist ein Hash aus Maschinen-ID und PID-Namensraum (Inode von `/proc/self/ns/pid`). Die Maschinen-ID sind die ersten 8 Zeichen von `/etc/machine-id`, wenn sie Hex sind. Sonst nimmt ElageR eine Ersatz-ID aus `machine-id` im Zustandsordner; sie gilt je OS-Benutzer. Damit bleibt der Name unter 63 Zeichen.
  - Danach folgt die eigentliche Änderung (die Upgrade-Logik der CAD-Erweiterung, weiterhin zusätzlich unter `BEGIN IMMEDIATE` bzw. `pg_advisory_xact_lock`/`GET_LOCK`). Anschließend wird die Spalte wieder gelöscht (`DROP COLUMN`; PostgreSQL `DROP COLUMN IF EXISTS`). Das mitgelieferte SQLite kann `DROP COLUMN`; einem SQLite vor 3.35 nennt ElageR klar, was von Hand zu tun ist. Hat PostgreSQL viele gelöschte Spalten angesammelt (über 1000 von höchstens 1600), legt ElageR `elager_temp` neu an. Geprüft wird unter der DDL-Sperre und einer Tabellensperre, dass kein Marker steht.
  - Legen zwei Starter `elager_temp` gleichzeitig an, ist das kein Fehler (PostgreSQL meldet dann trotz `IF NOT EXISTS` 23505/42P07). Die Tabelle hat in allen Datenbanken den Primärschlüssel `id`.
  - Ein ElageR, das währenddessen auf derselben Datenbank startet, wartet mit Meldung („Warte auf das laufende Upgrade der ElageR-Erweiterung auf v2 (Rechner X, PID n) …“), bis der Marker weg ist. Danach prüft es die Version erneut. Über IPC meldet es solange den Zustand `connecting: warte auf Upgrade-Marker …`.
  - Die Wartezeit ist `ELAGER_UPGRADE_WAIT` Sekunden, Standard 120. Sie begrenzt Warten und Zurückziehen zusammen. Bleibt der Marker länger stehen, nennt der Fehler Rechner, PID und Wartezeit und sagt, wie die Spalte von Hand zu entfernen ist.
  - Einen verwaisten Marker räumt ElageR selbst ab. Verwaist heißt: gleiche ID und gleicher Rechnername, und die PID läuft nicht mehr – oder der Marker trägt genau den Namen dieses Prozesses, wurde aber nicht von ihm gesetzt (PID nach Absturz neu vergeben, etwa PID 1 in einem neu gestarteten Container).
  - Entschieden wird das nur unter Linux, wenn Maschinen-ID und PID-Namensraum bekannt sind. Sonst (macOS, Windows, nicht beschreibbarer Zustandsordner) ist die ID zufällig, und Marker werden nie automatisch entfernt, nur abgewartet. Das ist sicher. Räumen zwei Starter denselben Marker gleichzeitig, gilt eine schon verschwundene Spalte als erledigt. Mit `--readonly` wird ein solcher Marker nur gemeldet, nicht abgewartet.
  - Setzen zwei Prozesse gleichzeitig einen Marker, zieht einer zurück und wartet eine zufällige Zeit; insgesamt höchstens `ELAGER_UPGRADE_WAIT`. Das Upgrade läuft damit genau einmal.
  - `elager db uninstall --purge` entfernt `elager_temp` mit, außer ein anderes ElageR hat gerade einen Marker gesetzt. Geprüft wird in derselben Transaktion unter der DDL-Sperre: PostgreSQL mit Tabellensperre, SQLite mit `BEGIN IMMEDIATE`. MySQL/MariaDB serialisiert nur über `GET_LOCK`.
- **IPC-Kanal** je Datenbank und je Port, damit ein zweiter Prozess die laufende Instanz benennen und `--mcp` mit ihr sprechen kann.
  - Linux/macOS: Unix-Socket `db-<hash>.sock`/`port-<port>.sock`. Der Ordner ist `$RUNTIME_DIRECTORY` (systemd `RuntimeDirectory=`), sonst `$XDG_RUNTIME_DIR/elager`, sonst `/run/user/<uid>/elager`, sonst `~/.local/state/elager/run`.
  - Rechte: Ordner 0700, Socket 0600. Verbindungen werden nur vom selben Benutzer angenommen (`SO_PEERCRED`); Clients ignorieren fremde oder für andere beschreibbare Ordner.
  - Die besitzenden `flock`-Sperren liegen im Zustandsordner und überleben eine Abmeldung. Verschwindet der Socket (die Abmeldung leert `/run/user/<uid>`), legt der Server ihn binnen 10 s neu an.
  - Windows: Named Pipe `\\.\pipe\elager-<benutzer>-db-<hash>`.
  - Lässt sich kein IPC-Kanal anlegen (gehärteter Dienst), läuft ElageR mit Warnung ohne IPC.
  - Der Hash (FNV-1a, 64 bit) stammt aus der Datenbank-Identität ohne Zugangsdaten.
  - Protokoll: zeilenweises JSON (`hello` mit Zustand `connecting`/`ready`/`error: …`, `mcp`), Zeilen höchstens 64 MB.
- **Zweiter Start auf derselben Datenbank oder demselben Port:**
  - Ein zweites `elager serve` für dieselbe Datenbank meldet die laufende Instanz (PID, Adresse, Modus) und öffnet ohne `--no-browser` deren Oberfläche (Rückgabewert 0). Mit `-f` endet es mit Rückgabewert 79 (siehe unten).
  - Ein zweiter ElageR-Server auf demselben Port wird mit PID und Datenbank der laufenden Instanz abgewiesen.
  - Belegt ein anderes Programm (oder ElageR eines anderen Benutzers) den Port, gibt es eine klare deutsche Meldung.
- **`elager --mcp`** (und `elager mcp`) öffnet die Datenbank nicht mehr selbst, sondern reicht stdin/stdout an die laufende Instanz *dieser* Datenbank weiter. Die Werkzeuge sind dieselben wie unter `/mcp`.
  - Läuft beim eigenen Start keine, startet es `elager serve` im Hintergrund (höchstens zweimal, siehe Review-Befunde). Dabei gibt es nur die neutralen Optionen weiter: `--config`, `--ini`, `--db`, `--doc-root`, `--path-map`, `--bind`, `--log`, `--user`, `--token`, `--ai-user`. Der Browser bleibt zu. Sobald die Instanz antwortet, verbindet es sich; sie läuft danach weiter.
  - `--readonly`/`--ai-readonly` am Client schränken nur dessen Sitzung ein. Scheitert der Start, kommt der echte Fehler an.
  - Endet die Instanz, bekommen offene Anfragen einen JSON-RPC-Fehler. Der Client wartet, bis wieder eine Instanz dieser Datenbank läuft, verbindet sich dann neu und spielt `initialize` und `notifications/initialized` erneut ein. Selbst startet er dabei keine (siehe Review-Befunde).
  - **Die MCP-Einrichtung in Claude Code (`/usr/bin/elager --mcp --ini …`) kann bleiben, wie sie ist.** Läuft auf dem eingestellten Port schon die Instanz einer anderen Datenbank, startet `--mcp` ohne `--bind` den Server ohne HTTP (`--ipc-only`).
  - `ELAGER_MCP_STANDALONE=1` stellt das alte Verhalten her (nur für Tests).
- `elager db install`/`uninstall` verweigern, solange eine Instanz für die Datenbank läuft („zuerst beenden“). `db info`/`db ddl` laufen weiter.
- Neuer Befehl `elager status`: listet die laufenden Instanzen mit PID, Adresse, Datenbank, Zustand und IPC-Pfad. Der Start meldet den IPC-Pfad im Log.
- **Hintergrundstart:**
  - Hintergrundstart (`serve` ohne `-f`), `--mcp` und der Aufbau der MCP-Sitzung warten 30 s (`ELAGER_START_WAIT`) plus die Marker-Wartezeit `ELAGER_UPGRADE_WAIT` plus 10 s Puffer. Damit beendet ein Hintergrundstart nie einen Server, der noch auf einen Marker wartet. Ein Start, der auf ein Upgrade anderswo wartet, bricht also nicht nach 30 s ab. Läuft die Zeit doch ab, nennt die Meldung den Grund (etwa den wartenden Marker) und die Logdatei.
  - Der Elternprozess meldet nur die PID seines eigenen Kindes (geprüft über IPC oder die PID-Datei).
  - Die PID-Datei schreibt der Server selbst. Er überschreibt sie nicht, solange sie einen anderen laufenden Prozess nennt.
- `ELAGER_DB_URL` und `ELAGER_TOKEN` werden nach dem Einlesen aus der eigenen Umgebung entfernt (vor dem Start der Laufzeitumgebung), damit Browser, KiCad, SolidCraft & Co. sie nicht erben.
- Die Einzelinstanz-Erkennung über IPC gilt je OS-Benutzer. Ein Dienst unter einem anderen Benutzer wird von einem `--mcp` auf dem Desktop nicht gefunden. Mehrbenutzerbetrieb ist ausdrücklich nicht Ziel.
- Handbuchseiten `elager(1)` in allen fünf Sprachen und README nachgezogen: `--mcp` als Weiterreichung, `status`, Abschnitt Einzelinstanz mit Versionsschutz und Upgrade-Marker, `RUNTIME_DIRECTORY`, `ELAGER_UPGRADE_WAIT`, `ELAGER_START_WAIT`.
- **Integrationstests** (`tests/einzelinstanz.rs`) mit Wegwerf-SQLite-Datenbanken, optional mit PostgreSQL (`ELAGER_TEST_PG_URL`). Sie decken ab:
  - zwei Instanzen auf verschiedenen Datenbanken und Ports (SQLite+SQLite, PostgreSQL+SQLite);
  - `--mcp` landet bei der richtigen Instanz;
  - zu neue Erweiterung wird abgewiesen;
  - Hintergrundstart und `--mcp` warten auf einen Marker länger als die Basis-Wartezeit;
  - `db uninstall` unter eigenem Marker, `--purge` entfernt `elager_temp`;
  - ein Marker mit dem eigenen Namen, den der Prozess nicht gesetzt hat (wiederverwendete PID);
  - ein Marker von außerhalb eines PID-Namensraums (`unshare -rpf`) wird von innen nicht abgeräumt;
  - PostgreSQL ohne `elager_temp` mit gleichzeitigen Starts, gleichzeitiges Abräumen desselben verwaisten Markers, Neuanlage nach über 1000 gelöschten Spalten;
  - Warten auf einen Marker, Abbruch mit Hinweis, Abräumen verwaister Marker;
  - nach dem Upgrade bleibt kein Marker zurück;
  - gleichzeitige Starts aktualisieren genau einmal.

  Tests, die Testhaken brauchen (`ELAGER_TEST_MARKER_HOLD_MS`, `ELAGER_TEST_PRESET_OWN_MARKER`, nur in Debug-Builds), sind im Release-Build ausgelassen.
  MySQL/MariaDB ist nicht getestet. Der Windows-Teil (Named Pipes) ist nur kompiliert, nicht ausgeführt.
- **Review-Befunde (Fable):**
  - **Kein Neustart über `--mcp` mehr:** Der Proxy startet einen Server nur beim eigenen Start, höchstens zweimal. Beim Wiederverbinden startet er nie einen. Ein absichtlich gestoppter Server (`kill`, `systemctl --user stop elager`, `db install`, Sicherung zurückspielen, Binary tauschen) bleibt gestoppt, und der systemd-Unit kommt kein unverwalteter Daemon mehr zuvor. Bis wieder eine Instanz läuft, bekommen Anfragen einen JSON-RPC-Fehler mit Hinweis, wie sie zu starten ist.
  - **Geordnetes Beenden:** Bei SIGTERM/Strg-C schickt der Server jeder MCP-Sitzung über IPC `{"bye":"stopped"}` und schließt sie; der Proxy leitet das nicht weiter, sondern wartet auf eine neue Instanz.
  - **Bleibende Fehler über Rückgabewerte statt Meldungstext:** 79 = Datenbank oder Port schon von einer ElageR-Instanz dieses Benutzers belegt (IPC, SQLite-Inode-Sperre, Port), 65 = Datenbank weist ab, bis jemand eingreift (Erweiterung zu neu, Marker bleibt stehen, keine EleLa-Datenbank, SQLite-Datei lässt sich nicht öffnen), dazu 77 und 78. Der Starter reicht den Rückgabewert des Hintergrundprozesses durch; `--mcp` wiederholt solche Starts nicht. Die systemd-Unit hat `RestartPreventExitStatus=65 77 78 79` und `SuccessExitStatus=77 78 79`: Ein `serve -f`, dessen Datenbank schon läuft, endet mit 79 und lässt die Unit nicht in eine Fehlschleife laufen.
  - **Keine Desktop-Benachrichtigung** für einen Server, den `--mcp` startet (`ELAGER_MCP_SPAWNED=1`); der Proxy meldet den Fehler dem MCP-Client. Ein solcher Start gibt sich auch nicht mit einem ElageR ohne IPC auf dem Port zufrieden (Rückgabewert 79 statt 160 s Warten).
  - **`--mcp` neben einer anderen Datenbank:** Ohne `--bind` und mit belegtem eingestelltem Port startet `--mcp` den Server ohne HTTP-Server (`elager serve --ipc-only`, nur MCP über IPC). Neue Option `--ipc-only`.
  - **Abgebrochener Werkzeugaufruf:** Bricht die Verbindung während eines `tools/call` ab, heißt es „Ergebnis unbekannt – vor einer Wiederholung prüfen (z. B. mit recent_movements oder audit_trail)“ statt „bitte wiederholen“; so entstehen keine doppelten Buchungen.
  - **Passwörter in Query-Parametern** (`password`, `sslpassword`, `sslkey`, MySQL `ssl-key`, `pwd`) werden in Log, `elager status` und IPC-`hello` maskiert.
  - Anfragen, die beim ersten Start länger als `ELAGER_START_WAIT` auf die Instanz warten (z. B. `initialize` bei hängendem Marker), bekommen einen verständlichen JSON-RPC-Fehler, statt in den Timeout des Clients zu laufen. Ein leeres Batch `[]` bekommt `-32600 Invalid Request`; Fehler zu Batch-Anfragen kommen als ein Array.
  - Marker-Anweisungen (`ALTER TABLE elager_temp …`) warten höchstens 5 s auf Tabellensperren (PostgreSQL `lock_timeout`, MySQL `lock_wait_timeout`).
  - `serve` im Hintergrund gibt `--db` und `--token` nicht mehr in der für alle lesbaren Kommandozeile des Hintergrundprozesses weiter, sondern über die Umgebung.
  - Schema v3 (PR `feat/variante-cad-dateien`) ist eingebunden: Versionsschutz und Upgrade-Marker gelten für v3; die DDL der Aktualisierung bricht nach 60 s ab und entfernt dabei ihren Marker. Ein ElageR, das nur v2 kennt, startet auf einer v3-Datenbank nicht.
  - Port-Prüfung aus PR `feat/desktop-dateien` eingebunden: Gehört der Port einem anderen OS-Benutzer, endet `serve` mit 77, auch vor dem IPC-Claim.
  - Windows: Die Sperrdatei einer SQLite-Datenbank nennt den Halter jetzt in einer lesbaren `.info`-Datei daneben. Die Named Pipes haben noch keine eigene Zugriffsliste und keine Prüfung der Gegenseite (Handbuch und README sagen das); ElageR unter Windows nur für einen Benutzer je Rechner einsetzen.
  - Doku: Sperren gelten je OS-Benutzer; unter Windows ist der Schlüssel der Pfad, nicht die Inode.
  - Tests: `notify-send`-Attrappe im `PATH` statt entferntem D-Bus (Benachrichtigungen werden gezählt), `Mcp::call` mit Zeitlimit, neue Tests für Neustart-Verbot nach Stopp (auch bei Port einer anderen Datenbank), bleibenden Startfehler ohne Wiederholung, `--mcp` ohne `--bind` neben einer anderen Datenbank, Rückgabewerte 65/79.

### 2026-12-07 – Bauteil: CAD-Dateien (STEP, SolidCraft, GLB …) direkt an der Variante (PR `feat/variante-cad-dateien`)

- Unter „▾ CAD“ einer Variante gibt es den neuen Block „3D / CAD-Dateien“, für jede Variante, auch ohne Gehäuse: zugeordnete Dateien mit Art (step, sc, glb, stl, obj, wrl, fcstd, f3d, other) und Zustand (gefunden / fehlt; außerhalb der freigegebenen Dokumentordner „nicht geprüft“, damit sich die Existenz beliebiger Dateien nicht abfragen lässt und nicht gemappte UNC-Pfade keinen Netzzugriff auslösen), Knöpfe „3D“ (öffnet den 3D-Viewer), „SolidCraft“ (für `.sc` und STEP) und ✕ (Zuordnung entfernen, die Datei bleibt). Neue Dateien über ein Pfadfeld mit Dateiauswahl und optionaler Bemerkung; `file://`-Adressen werden zu Pfaden (`file:///C:/x` → `C:/x`, `%20` dekodiert). Doppelte Zuordnungen werden abgelehnt, auch bei gleichzeitigem Zuordnen.
- 3D-Modelle, die über die Footprints gefunden werden, haben ebenfalls einen Knopf „3D“, wenn sie in den freigegebenen Dokumentordnern liegen.
- Eine Variante ohne Gehäuse kann ihr Gehäuse direkt im CAD-Bereich zugewiesen bekommen.
- Neue Erweiterungstabelle `elager_cad` (ElageR-Erweiterung v2; EleLa hat dafür kein Feld): `ID`, `variante_guid` (IDGUID der Variante), `path`, `kind`, `bemerkung`, `ts`, `username`; eindeutig je Variante und Pfad (ab v3 über `path_hash`, siehe unten). `ts`/`username` und das Protokoll in `elager_audit` pflegen Trigger wie bei den EleLa-Tabellen (SQLite, PostgreSQL, MySQL/MariaDB).
- Upgrade v1 → v2 automatisch beim Start des GUI-Servers (`serve`, erst wenn er den Port belegt hat; nicht in `mcp`, nie mit `--readonly`). Es läuft unter einer Datenbanksperre und liest die Version darunter neu: SQLite in einer `BEGIN IMMEDIATE`-Transaktion, PostgreSQL in einer Transaktion mit `pg_advisory_xact_lock` und `lock_timeout` 5 s, MySQL/MariaDB mit `GET_LOCK('elager_ddl')` (Version zuletzt). Gleichzeitige Starts führten auf PostgreSQL vorher zu `duplicate key … pg_type_typname_nsp_index`. `elager db install` legt erst die v1 vollständig an (mit `ddl_version` 1) und hebt dann auf v2; scheitert der CAD-Teil, bleibt eine gültige v1. Die Funktion gilt erst ab eingetragener Version 2 als verfügbar; sonst zeigt ElageR keine Dateien und weist darauf hin, dass sie beim nächsten Serverstart eingerichtet wird (ohne Erweiterung: an den Administrator wenden). `elager db uninstall --purge` lässt die Tabelle (Benutzerdaten) stehen.
- Pflegefelder per Trigger: Ist die ElageR-Erweiterung installiert, setzt ElageR beim Anlegen und Ändern (`crud`) `AendDatum`, `IDGUID` und `IDGUIDT` nicht mehr selbst; die Trigger füllen sie mit Uhr und Zeitzone des Datenbankservers (INSERT: fehlende Felder; UPDATE: neues `AendDatum`/`IDGUIDT`, wenn der Schreiber es nicht setzt; in allen drei Dialekten geprüft). Ohne Erweiterung stempelt weiterhin die Anwendung.
- Beim Löschen einer Variante oder eines Bauteils werden die Zuordnungen mit gelöscht.
- API: `GET /api/parts/{id}/cad` liefert je Variante `files` (`id`, `path`, `kind`, `exists`, `allowed`, `viewable`), bei 3D-Modellen zusätzlich `allowed`/`viewable`; `POST /api/variants/{id}/cad-files` `{path, bemerkung?}`, `DELETE /api/cad-files/{id}`.
- MCP: `get_part` zeigt je Variante `cad_files`; neue Werkzeuge `link_cad_file` und `unlink_cad_file` (gesperrt mit `--ai-readonly`).
- Fix Zeitstempel: sqlx eröffnet PostgreSQL-Sitzungen mit `TimeZone=UTC` und MySQL-Sitzungen mit `time_zone='+00:00'`. Dadurch schrieben die Trigger (`localtimestamp`/`NOW()`) in `elager_audit`, `elager_cad.ts` und ergänztem `AendDatum` UTC statt der Zeit nach Einstellung des Datenbankservers. Jetzt gilt die Einstellung des RDBMS: PostgreSQL übernimmt nach dem Verbinden die Zeitzone, die der Server ohne Client-Vorgabe wählen würde (`ALTER ROLE/DATABASE … SET timezone`, sonst die Server-Zeitzone laut `log_timezone`), MySQL/MariaDB behält die `time_zone` des Servers. Die Uhr des ElageR-Rechners spielt keine Rolle. Bereits geschriebene Protokolleinträge bleiben in UTC.
- Review-Befunde (Fable), Erweiterung jetzt **v3**:
  - Stempeln je Tabelle statt global. Beim Laden des Schemas merkt sich ElageR je Tabelle, ob der Stempel-Trigger der Erweiterung existiert. Dafür liest es `sqlite_master`, `pg_trigger` bzw. `information_schema.triggers`. Fehlt der Trigger, setzt `crud` `IDGUID`, `IDGUIDT` und `AendDatum` selbst. Das betrifft Tabellen aus einem späteren EleLa-Update und alle Tabellen nach `db uninstall`.
  - `elager_cad` ist eindeutig je (`variante_guid`, `path_hash`) statt über den Pfad. Das löst den MySQL-Präfix `path(191)` ab, der lange Pfade mit gleichem Anfang als Duplikat abwies. `path_hash` ist SHA-256 (hex) des normalisierten Pfads und wird von ElageR berechnet, auf allen Datenbanken gleich. Windows-Pfade (Laufwerk, UNC, `\`, `($…)`) vergleicht ElageR ohne Groß-/Kleinschreibung und mit beliebigem Schrägstrich, andere Pfade exakt. MySQL legt die Tabelle mit `DEFAULT CHARSET=utf8mb4` an.
  - Aufräumen: Der neue Trigger `elager_cad_cleanup` (AFTER DELETE auf `bauteilvariante`) entfernt die Zuordnungen einer Variante, auch wenn EleLa sie löscht.
  - Upgrade v2 → v3 beim Start von `serve`: füllt `path_hash` für vorhandene Zeilen, führt Doppel nach dem neuen Schlüssel zusammen (die älteste Zeile bleibt), entfernt einmal die Zuordnungen bereits gelöschter Varianten und tauscht den Index. Die Umstellung wird weder gestempelt noch protokolliert. Auch v1 → v3 geht in einem Schritt.
  - PostgreSQL: `lock_timeout` steht jetzt vor der Sperre, und die Advisory-Sperre wird höchstens 20 s lang versucht (`pg_try_advisory_xact_lock`) statt unbegrenzt gewartet. `serve` bricht die Aktualisierung zusätzlich nach 60 s ab und startet trotzdem.
  - MySQL: Die Verbindung mit `GET_LOCK` wird nach dem Upgrade geschlossen, nicht in den Pool zurückgegeben. Auch ein Abbruch gibt die Sperre frei.
  - `ddl_version` sinkt nie mehr: `db install` markiert eine höhere Datenbank nicht kurz als v1.
  - PostgreSQL: Eine `TimeZone` in der Verbindungs-URL hat Vorrang vor der Server-Zeitzone. `elager_cad_audit_fn` rechnet mit `bigint`.
  - `docs/DATENMODELL.md` beschreibt `path_hash`, den Aufräum-Trigger, die Sperrzeiten, das Stempeln je Tabelle und den Rückfall auf `log_timezone`.

### 2026-12-07 – 3D-Viewer für CAD-Dateien im Projektordner (PR `feat/cad-viewer`)

- In der Dateiübersicht eines Projekts haben CAD-Dateien einen Knopf „3D“. Er öffnet einen eigenständigen Viewer, der kein CAD-Programm braucht: drehen, verschieben, zoomen, Ansichten Schräg/Oben/Vorne/Seite, Außenmaße in mm.
- GLB, STL, OBJ und STEP liest der Browser direkt (three.js; STEP mit OpenCascade als WebAssembly über `occt-import-js`, LGPL-2.1; die WebAssembly-Datei ist 7,6 MB groß, wird unkomprimiert ausgeliefert, danach vom Browser zwischengespeichert, und das Programm wird um diese Größe größer). Beides wird erst beim Öffnen eines Modells geladen. Für SolidCraft (`.sc`) und FreeCAD zeigt der Viewer das gleichnamige Netz daneben (`Gehaeuse.sc` → `Gehaeuse.glb`); fehlt es, sagt die Meldung, welche Datei anzulegen ist. Auch bei STEP hat ein gleichnamiges GLB Vorrang.
- Ein Klick auf den Namen einer solchen Datei öffnet den Viewer; heruntergeladen wird über „Herunterladen“ im Viewer.
- SolidCraft-Konstruktionen haben zusätzlich den Reiter „Konstruktion“: Vorschaubild, Komponenten und Features in Timeline-Reihenfolge, gelesen aus dem Container (`container.json`, `document.json`, `cache/thumbnail.png`). Die Körper selbst speichert SolidCraft als eigenes B-Rep, das nur SolidCraft liest.
- „In SolidCraft öffnen“ (im Viewer für `.sc` und STEP, in der Dateiliste für `.sc`): startet das lokale SolidCraft mit der Datei. Wie „In KiCad öffnen“ nur, wenn ElageR auf demselben Rechner läuft; das Programm wird im `PATH` gesucht (Linux `solidcraft`), unter macOS in `/Applications/SolidCraft.app`, unter Windows in `%LOCALAPPDATA%\Programs\SolidCraft` bzw. `Programme\SolidCraft`, oder über `ELAGER_SOLIDCRAFT`. API: `POST /api/open-solidcraft`.
- Neue Dateiendungen in der Art „3D/CAD“: `.glb`, `.obj`, `.sc`.
- API: `GET /api/files/model`, `GET /api/files/sc`, `GET /api/files/sc/thumb` (Pfade wie bei `/api/files`, nur innerhalb der `--doc-root`-Freigaben).
- Review-Befunde (Fable):
  - STEP-Dateien über 50 MB zeigt der Viewer nicht mehr an (eigene Grenze neben den 256 MB für Netze). Die Meldung empfiehlt ein gleichnamiges GLB daneben. Die Oberfläche prüft vorab auch `Content-Length`.
  - OpenCascade trianguliert STEP in einem Web Worker (`frontend/src/lib/occt.worker.js`). Die Seite friert nicht ein, und der Worker wird nach jeder Datei beendet. Damit ist auch der WebAssembly-Speicher wieder frei. Wechselt man vorher das Modell, wird der Worker abgebrochen.
  - Lizenz: Der LGPL-2.1-Text für `occt-import-js` und das enthaltene OpenCascade liegt unter `LICENSES/LGPL-2.1-only.txt`, der Hinweis mit Quelle im README.
  - Beim Wechsel des Modells verschwinden Name und Maße des vorigen sofort.
  - `.obj` kann auch eine Compiler-Objektdatei sein: Der Dateiname bleibt ein Link, nur der Knopf „3D“ öffnet den Viewer. Binäre `.obj` meldet er verständlich.
  - Die Knöpfe „SolidCraft“ erscheinen nur, wenn ElageR auf diesem Rechner läuft (`local` aus `/api/info`).
  - Eine SolidCraft-Datei wird für die Übersicht nur einmal geöffnet. Die Svelte-Warnung „Empty block“ und die Clippy-Warnung in `files.rs` sind behoben.

### 2026-12-07 – Bauteil: CAD-Daten je Variante (PR `feat/bauteil-cad`)

- CAD-Daten im Variantenbaum des Bauteil-Dialogs: „▸ CAD“ in der Zeile einer Variante klappt darunter ihre ECAD-Daten auf, gegliedert nach CAD-Programm (zunächst KiCad), gespeichert wie in EleLa:
  - Symbol an der Variante (`bauteilvariante.Library` + `LibraryRef`, eingegeben als `Bibliothek:Symbol`);
  - Footprints am Gehäuse der Variante (`gehause.LibraryRef` als JSON `{"F1": "Bibliothek:Footprint", …}`), mit Hinweis, wenn mehrere Varianten dasselbe Gehäuse nutzen;
  - 3D-Modelle aus der Footprint-Datei (`(model …)`), nur zur Ansicht.
- ElageR prüft Symbol, Footprint und 3D-Modelle gegen die lokalen KiCad-Bibliotheken (`sym-lib-table`/`fp-lib-table` der neuesten KiCad-Version, Pfadvariablen aus `kicad_common.json`, Umgebung und Installationsstandard; Symbol-Ordner `.kicad_symdir` von KiCad 9+) und zeigt gefunden/fehlt samt Dateipfad. Im Netzwerk ohne Token werden die Bibliotheken nicht geprüft. API: `GET /api/parts/{id}/cad`.
- Review-Befunde (Fable):
  - Speichern der Footprints ersetzt in `gehause.LibraryRef` nur die `F<n>`-Schlüssel. Andere Schlüssel und Nicht-Text-Werte bleiben unverändert. Vorhandene Footprints behalten ihren Slot (Lücken wie `F1`/`F3` bleiben), neue bekommen den nächsten freien `F<n>`. Die Oberfläche zeigt den echten Slot statt der laufenden Nummer. Die Antwort von `GET /api/parts/{id}/cad` enthält dazu je Variante `package_ref` (das gespeicherte JSON-Objekt). Als Footprint gelten nur noch `F<n>`-Schlüssel.
  - Symbol- und Footprint-Namen mit `/`, `\` oder `..` gelten als „nicht gefunden“. Kein Name kann aus dem Bibliotheksordner heraus zeigen.
  - Die CAD-Daten eines Bauteils werden einmal für alle aufgeklappten Varianten geladen, jede Symbolbibliothek einmal je Anfrage gelesen. Nach dem Speichern zeigen alle offenen Varianten den neuen Stand, auch bei geteiltem Gehäuse. Ungespeicherte Eingaben einer anderen Variante bleiben dabei erhalten.
  - Bibliothek und Symbolname werden vor dem Speichern auf die 70 Zeichen von EleLa geprüft (`VARCHAR(70)`), statt dass ein roher Datenbankfehler kommt.
  - Ausgeblendete 3D-Modelle: `(hide yes)` und das ältere bloße `hide` blenden aus, `(hide no)` nicht mehr.
  - Der Sprachschlüssel `part.tab.cad` heißt jetzt `cad.toggle`.

### 2026-12-07 – Desktop-Starter und systemd-Dienst (PR `feat/desktop-dateien`)

- Desktop-Starter `packaging/linux/elager.desktop` „ElageR“ (`elager serve`, Namen und Beschreibungen EN/DE/FR/ES/PT, mit `desktop-file-validate` geprüft): startet den Server im Hintergrund und öffnet die Oberfläche im Browser. Dazu das Programmsymbol `elager.svg` (wie das Favicon).
- systemd-User-Dienst `packaging/linux/elager.service` (`elager serve --foreground --no-browser`, `Restart=on-failure`, Log im Journal):
  - Datenbank und Optionen wie gewohnt aus `~/.config/elager`.
- Das `.deb` schaltet den Dienst für alle Benutzer ein (`postinst`: `systemctl --global enable elager.service`; `prerm` schaltet ihn beim Entfernen ab).
  - Er startet bei der nächsten Anmeldung, sofort mit `systemctl --user start elager`.
  - Für einen einzelnen Benutzer abschalten: `systemctl --user mask --now elager`.
- Dienst ohne Neustart-Schleife:
  - Läuft auf dem Port schon ein ElageR, endet auch `elager serve --foreground` mit 0 statt mit „Port belegt“.
  - Ist keine Datenbank konfiguriert, endet ElageR mit Exit-Code 78 (`EX_CONFIG`), und die Unit startet dann nicht neu (`RestartPreventExitStatus=78`).
  - Sonst höchstens 5 Starts in 5 Minuten.
- `elager serve` bei schon laufendem ElageR auf dem Port: öffnet dessen Seite im Browser (mit `--no-browser` nur der Hinweis) und endet mit 0 statt mit „Port ist schon belegt“.
  - So öffnet der Starter bei laufendem Dienst einfach den Browser.
  - Ob ElageR antwortet, erkennt das Programm am Titel der Startseite. Läuft ein fremdes Programm auf dem Port, kommt weiterhin die Fehlermeldung.
- Scheitert der Start im Hintergrund ohne Terminal (z. B. per Starter: keine Datenbank konfiguriert, Port von fremdem Programm belegt), zeigt ElageR den Fehler als Desktop-Benachrichtigung (`notify-send`, Linux).
- Browser-Adresse: Bei Bindung an `0.0.0.0`/`::` öffnet ElageR immer `http://localhost:PORT`. So landen Erststart und erneuter Klick auf dem Starter im selben Origin (gespeicherte Einstellungen). Ließ sich der Browser nicht öffnen, steht das in der Ausgabe.
- Starter und Dienst rufen `elager` aus dem PATH bzw. `/usr/bin/elager` auf. Wer das `tar.gz` an einen anderen Ort entpackt, passt `Exec`/`ExecStart` an.
- `ElageR.ini`: Beim Speichern der Einstellungen schreibt ElageR jetzt auch die Standardwerte aller Einträge mit Standard in die Datei, z. B. `[Server] Bind=127.0.0.1:8484`, `AiUser=KI-Agent` und `[Farnell] Store`. Geleerte Einträge bekommen wieder ihren Standard. So sieht man in der Datei, welche Adresse und welcher Port gelten. Einträge ohne Standard (Schlüssel, Token) bleiben draußen; die `EleLa.ini` bleibt unverändert, dort gelten weiter EleLas eigene Standards.
- `deploy.sh`/`deploy.fish` packen Starter, Symbol und Dienst ein:
  - `.deb`: nach `/usr/share/applications/`, `/usr/share/icons/hicolor/scalable/apps/` und `/usr/lib/systemd/user/`.
  - `tar.gz`: in den Ordner `linux/`.
  - Installation ohne `--deb`: ebenfalls an diese Orte, danach `update-desktop-database` und `gtk-update-icon-cache`.
- `--rerun`: Ein laufender Dienst wird mit `systemctl --user restart elager` neu gestartet. Seine PID wird nicht mehr beendet und losgelöst neu gestartet.
- Review-Befunde (Fable):
  - Mehrere Benutzer: ElageR steigt nie in die Instanz eines anderen OS-Benutzers auf dem Port ein. Unter Linux liest es die UID des lauschenden Sockets aus `/proc/net/tcp` und `/proc/net/tcp6`. Gehört der Port einem anderen Benutzer, endet `serve` (Starter wie Dienst) mit einer klaren Meldung und Exit 77. Der global eingeschaltete Dienst des zweiten Benutzers läuft so nicht in eine Neustart-Schleife und öffnet nicht die Instanz des ersten.
  - Unit: `RestartPreventExitStatus=77 78` und `SuccessExitStatus=77 78`. Ohne Datenbank oder bei fremdem Port bleibt nach der Anmeldung keine *failed*-Unit stehen. `After=graphical-session.target`, damit KiCad aus dem Dienst die Anzeige findet.
  - `postinst` schaltet den Dienst nur bei der Erstinstallation ein. Ein Upgrade lässt ein `systemctl --global disable` des Admins stehen.
  - `serve -f` prüft vor dem Öffnen der Datenbank, ob dort schon ElageR läuft. Vorher wurde bei jedem Dienststart erst die Datenbank verbunden.
  - Handbuch (5 Sprachen) und README beschreiben Exit 0 bei laufender Instanz, Exit 77 und 78, die Desktop-Benachrichtigung, die mitgelieferte Unit und den Starter.
  - `deploy.sh`/`deploy.fish`: Ein Fehler bei `systemctl --user daemon-reload` wird gemeldet. Argumente nach `--` beim Dienst-Neustart ergeben einen Hinweis, dass sie nicht gelten.
  - SPDX-Kopfzeilen in `postinst`, `prerm` und `elager.desktop`.
  - Nebeneffekt der Standardwerte in der `ElageR.ini`: Weil sie fest in der Datei stehen, erreicht eine spätere Änderung eines Standards bestehende Installationen nicht. Wer den neuen Standard will, leert den Eintrag in den Einstellungen.

### 2026-12-03 – Projekt-Ablauf Mikrofonverstärker (PR `feat/projekt-mikrofon`)

- `deploy.sh`/`deploy.fish` brechen beim Bauen als root (`sudo ./deploy.sh`) mit klarer Meldung ab: sonst baut roots Rust-Toolchain (zu alt für `konnect-sexp`) und `frontend/` bzw. `target/` gehören danach root. `sudo` holt das Skript nur zum Installieren selbst; `--install-only` darf als root laufen.
- `deploy.sh`/`deploy.fish`: `--run` startet nach dem Installieren `/usr/bin/elager` im Hintergrund (ElageR-Argumente nach `--`); `--rerun` beendet laufende Server aus `/usr/bin/elager` per PID und startet sie mit denselben Argumenten, demselben Arbeitsordner und denselben `ELAGER_*`-Variablen neu (MCP-Instanzen über stdio bleiben unberührt; `--token`-Werte werden in der Ausgabe maskiert).
- Hintergrundserver: Die PID-Datei heißt jetzt wie die Logdatei mit `.pid` (Standard weiterhin `elager.pid`). Vorher hieß sie immer `elager.pid`, sodass Instanzen mit Logs im selben Ordner sich die PID-Datei gegenseitig überschrieben und beim Beenden löschten. Handbuchseiten in allen Sprachen angepasst.
- Projektansicht: Die Reiterleiste (Stückliste, Dokumente, Bilder, Projektordner) war unsichtbar – als scrollende Flex-Zeile im scrollenden Raster auf 0 px Höhe gedrückt. Reiter brechen jetzt um statt zu scrollen (auch Bauteil-Details und Einstellungen).
- Formulare: Projektordner bekommt einen Ordner-Auswahlknopf, Dokument-/PDF-Pfade und Datenblätter einen Datei-Auswahlknopf (`FormDialog`-Typen `dir`/`file`). Die Auswahl öffnet bei unbrauchbarem Startwert (URL, `($P)\…`, gelöschter Ordner) im übergeordneten bzw. Standardordner.
- Ordnerauswahl in Formularen: Ihre Knöpfe schickten das umgebende Formular ab (Speichern ohne Absicht); jetzt `type="button"` und kein verschachteltes `<form>` mehr.
- „In KiCad öffnen“ in der Projektansicht (`POST /api/open-kicad`): öffnet die `.kicad_pro` des Projektordners (gleichnamige bevorzugt; Schaltplan/Platine öffnen ihr Projekt) mit KiCad selbst (`kicad` im PATH oder `~/.local/bin`, KiCad-AppImage, Flatpak, macOS `open -a KiCad`, Windows `Program Files\KiCad\…\bin\kicad.exe`; `ELAGER_KICAD` setzt das Programm fest) – nicht mit dem Standardprogramm, das `.kicad_pro` als JSON im Texteditor öffnet. Ohne gefundenes KiCad meldet ElageR „KiCad nicht startbar … (ELAGER_KICAD setzen)“; nur ein Schaltplan oder eine Platine ohne `.kicad_pro` fällt auf das Standardprogramm zurück. Der Knopf erscheint, sobald ElageR auf `127.0.0.1` lauscht; ohne freigegebenen Ordner (`--doc-root`/`DocRoot`) erklärt er beim Klick, was einzutragen ist.
- Summenstückliste (Reiter im Projekt, `GET /api/projects/{id}/summary?quantity=N`, MCP-Werkzeug `project_summary`): je Bauteilvariante Referenzen, Werte, Gehäuse, Menge je Platine und gesamt, Bestand, Fehlmenge und das günstigste Lieferantenangebot (Lieferant, Bestellnr., Stückpreis, Bestellmenge nach VPE, Kosten) samt Summe der Fehlteile; Positionen ohne Variante nach Wert und Footprint zusammengefasst. Export als CSV (`;`, Dezimalzeichen der Sprache, UTF-8 mit BOM).
- 3D-Ansicht (Reiter „3D-Ansicht“ im Projekt, `GET /api/board3d?path=…`): ElageR exportiert die Platine des Projektordners mit `kicad-cli pcb export glb` (Bauteile, Leiterbahnen, Pads, Bestückungsdruck, Lötstopp) und zeigt sie mit three.js zum Drehen, Verschieben und Zoomen (Ansichten oben, unten, schräg). Der Export liegt im Cache (`~/.cache/elager/board3d`) bis sich die `.kicad_pcb` ändert; Bauteile ohne 3D-Modell in der KiCad-Bibliothek werden unter der Ansicht genannt (sprachunabhängig aus der kicad-cli-Ausgabe gelesen). three.js wird erst beim Öffnen des Reiters geladen.
- Gerber-Ansicht (Reiter „Gerber“, `GET /api/gerbers?path=…`): zeichnet die Fertigungsdateien (Gerber und Bohrdateien; Ordner mit den meisten davon, ohne Backups) im Browser. Standard ist eine Ansicht wie in GerbView: alle Lagen in Platinenkoordinaten übereinander auf Schwarz, jede in eigener Farbe (KiCad-Lagenfarben, im Browser änderbar und gespeichert), mit Lagenliste zum Ein- und Ausblenden und Deckkraftregler; dazu pcb-stackups realistische Ober- und Unterseite. Mausrad zoomt, Ziehen verschiebt. „In GerbView öffnen“ (`POST /api/open-gerbview`, nur lokal) übergibt denselben Satz an KiCads GerbView.
- KiCad-Programme werden gemeinsam gesucht (`src/kicadapp.rs`): Umgebungsvariable (`ELAGER_KICAD`, `ELAGER_KICAD_CLI`, `ELAGER_GERBVIEW`), PATH und `~/.local/bin`, KiCad-AppImages in `/opt`, `~/Applications`, `~/.local/bin`, Flatpak, macOS `/Applications/KiCad`, Windows `Program Files\KiCad\<Version>\bin`.
- Formulardialoge: Alle Dialoge einer Seite teilten sich die Formular-ID `form-dialog`, sodass „Speichern“ immer das erste Formular der Seite abschickte – „Dokument hinzufügen“ im Projekt und in den Bauteil-Details Variante, Lieferant und Lagereintrag speicherten nicht. Jeder Dialog hat jetzt eine eigene ID.
- Formulardialoge: Bei Neuanlagen wurden Vorbelegungen (Datum eines Dokuments, Menge 1 einer Position, Status/SMD einer Variante, VPE und Variante eines Lieferanten, Bauteiltyp) nicht gesendet, weil nur geänderte Felder übertragen wurden. Neue Datensätze senden jetzt alle ausgefüllten Felder.
- Lieferanten eines Bauteils: Der Dialog hat das Feld „Notiz / URL“ (`bemerkung`). EleLa hat für Lieferanten-Einträge keine URL-Spalte, daher verlinkt die erste URL der Notiz die Bestellnummer auf die Produktseite (sonst wie bisher die Startseite des Lieferanten); der übrige Notiztext steht unter der Bestellnummer. Varianten ohne Namen heißen in Auswahl und Tabelle nach Gehäuse bzw. Artikelnummer statt `#id`.
- Bauteile: Die Details öffnen als Vollbild-Popup (statt als dritte Spalte); schließen mit ✕, Esc oder Zurück im Browser. In der Bauteilliste bleibt die Adresse `#/parts/<id>`; Bauteil-Links in Projekt-Stückliste, Summenstückliste, Lager und Bestellungen öffnen das Popup über der aktuellen Seite (Strg-/Mittelklick öffnet weiterhin die Bauteilseite), Änderungen darin laden die Seite dahinter neu. Name, Kategorie, Info, Beschreibung und Datenblatt werden direkt im Popup bearbeitet – „Speichern“/„Verwerfen“ erscheinen bei Änderungen, der Knopf „Bearbeiten“ entfällt; ungespeicherte Änderungen fragen beim Schließen nach.
- `build.rs`: `cargo build` bettet die Oberfläche neu ein, sobald sich `frontend/dist` ändert (vorher konnte eine veraltete Oberfläche im Programm landen).
- Review-Befunde (Fable):
  - Bauteil-Popup: Ungespeicherte Änderungen an Name, Kategorie, Info, Beschreibung und Datenblatt bleiben erhalten, wenn das Popup nach dem Speichern einer Variante, eines Lieferanten oder Lagereintrags neu lädt; nur der Wechsel auf ein anderes Bauteil setzt das Formular zurück.
  - KiCad, GerbView: Ein Programm, das sofort mit Fehler endet (z. B. ohne grafische Sitzung), gilt nicht mehr als geöffnet; ElageR versucht den nächsten Kandidaten bzw. meldet den Fehler.
  - 3D-Ansicht: Ein abgebrochener Export (Zeitüberschreitung) löscht seine Zwischendatei; eine weitere Anfrage wartet höchstens 20 s auf einen laufenden Export und meldet dann „Ein anderer 3D-Export läuft noch“. Bereits exportierte Platinen warten nicht.
  - Summenstückliste: Positionen ohne Variante und ohne Referenz haben eindeutige Schlüssel. Gerber-Lagenliste: Dateien ohne erkannte Seite oder Art zeigen keine rohen Schlüssel mehr.
  - `/api/info`: Das ungenutzte Feld `open_local` entfällt.
  - `deploy.sh` meldet „Start fehlgeschlagen“ statt stumm abzubrechen; `--no-install` mit `--run`/`--rerun` wird abgelehnt (es würde das alte `/usr/bin/elager` starten).

### 2026-12-03 – Deploy-Skripte (PR `feat/lieferanten-api`)

- `deploy.sh` (bash) und `deploy.fish` (fish): bauen Oberfläche und Programm, erzeugen in `dist/` ein `elager-<version>-linux-x86_64.tar.gz`, ein Debian-Paket `elager_<version>_amd64.deb` (mit `dpkg-deb`, sonst übersprungen) und `SHA256SUMS`, und installieren nach `/usr/bin/elager`.
- Optionen: `--no-install` (nur Pakete), `--install-only` (nicht bauen), `--deb` (Installation über `dpkg -i`), `-h`/`--help`.
- Handbuchseiten aus `man/` (sofern vorhanden) kommen ins tar.gz, ins Debian-Paket und bei direkter Installation nach `/usr/share/man`.
- Nach der Installation werden die Version und ein Hinweis zum Neustart einer laufenden Hintergrundinstanz ausgegeben; laufende Prozesse werden nicht beendet. `dist/` ist in `.gitignore`.

### 2026-12-03 – Einstellungen: EleLa.ini und ElageR.ini (PR `feat/lieferanten-api`)

- Neue Reiter unter Einstellungen zum Bearbeiten der **EleLa.ini** (alle Parameter der EleLa-Hilfe als Formular, unbekannte Einträge roh) und der neuen **ElageR.ini**. Die Dateien werden zeilengenau geändert: Kommentare, Reihenfolge, BOM, ANSI/UTF-8 und CRLF bleiben erhalten; vorher wird `.bak` angelegt. Hat EleLa oder ein Editor die Datei zwischenzeitlich geändert, wird nicht überschrieben.
- **ElageR.ini** (`--config`, `ELAGER_CONFIG`): Pfad zur EleLa.ini, Server-Einstellungen, Dokumentordner, Pfadübersetzung, Zugangsdaten für Mouser, DigiKey, Farnell, TME und LCSC. Kommandozeile und Umgebung haben Vorrang. Neue Datei nur für den Eigentümer lesbar (Unix 0600).
- Geheimnisse (DB-Passwort, Token, API-Schlüssel) verlassen den Server nie. „Verbindung testen“ benutzt das gespeicherte Passwort nur für den gespeicherten Server.
- Pfadauswahl für jedes Verzeichnis- und Dateifeld (Ordner des Servers, `/api/fs`).
- Doku der Distributor-Schnittstellen: `docs/LIEFERANTEN-APIS.md`.
- Nach Review: Wer Datenbanktyp, Server, Port oder Benutzer ändert, muss das Passwort neu eingeben (sonst ginge das gespeicherte an einen fremden Server). Geleerte Felder entfernen den Eintrag, damit EleLa seinen Standard nimmt. Bei doppelten Einträgen gilt wie in EleLa der erste.
- Schreiben mit `fsync`, ohne kurz lesbare Temp-Datei, mit Eigentümer/Gruppe des Originals und Sperre gegen gleichzeitiges Speichern. Ist nur die Datei, nicht ihr Ordner beschreibbar (z. B. `/opt/EleLa`), wird an Ort und Stelle geschrieben; die Sicherung liegt dann im ElageR-Statusordner.
- Dokumentordner liefern nie `*.ini` (auch `*.ini.bak`), Datenbankdateien (`*.sq3` …), `.env` oder `.pem` aus. Ordnerauswahl und Verbindungstest sind im Netzwerk ohne Token gesperrt.
- Pfadauswahl übersetzt für die EleLa.ini zurück in EleLa-Pfade (`/mnt/pdc/…` → `\\PDC\…`) und startet bei relativen Pfaden im EleLa-Verzeichnis. Relative Pfade in der ElageR.ini gelten ab deren Ordner.
- Reiterwechsel, Wechsel auf eine andere Seite (Menü, Links, Suche, Zurück) und Schließen der Seite fragen bei ungespeicherten Änderungen nach. `Readonly=1` in der ElageR.ini sperrt die Einstellungsseite nicht mehr (nur `--readonly`).
- Zweite Review-Runde: Der Passwortschutz prüft das Ergebnis aller Änderungen einer Anfrage. Eine fremde, geteilte EleLa.ini wird an Ort und Stelle geschrieben, damit Eigentümer und Gruppe bleiben. Einstellungen lesen und schreiben im Netzwerk nur mit Token. Die Dateisperre gilt nur für Dateien (Ordner wie `archiv.db` und Keynote-Dateien bleiben sichtbar); unter Windows sind versteckte, System- und `AppData`-Einträge gesperrt.
- Server- und KI-Optionen sind jetzt global: `ELAGER_TOKEN`, `ELAGER_BIND`, `ELAGER_USER` und `ELAGER_AI_USER` wirkten bei `elager` ohne Unterbefehl bisher nicht (Token stillschweigend ignoriert); `elager --mcp --ai-readonly` geht jetzt.
- Handbuchseiten `elager(1)` und `elager.ini(5)` auf Englisch, Deutsch, Französisch, Spanisch und Portugiesisch (`man/`).
- Neuer Schalter `-m`/`--mcp`: nur MCP über stdin/stdout, nie HTTP-Server oder Hintergrundbetrieb. Die KI-Einrichtung schlägt `… elager --mcp --ini …` vor und als Programm `/usr/bin/elager` statt eines Build-Verzeichnisses.

### 2026-12-03 – Hintergrundbetrieb, `-f/--foreground` (PR `feat/bom-abgleich-werte`)

- `elager serve` (auch der Start ohne Unterbefehl) läuft auf allen Plattformen im Hintergrund: startet sich losgelöst neu, wartet bis der Server antwortet und meldet PID, Adresse und Logdatei. Schlägt der Start fehl, erscheint das Ende des Logs im Terminal; ist der Port belegt, wird gar nicht erst gestartet.
- `-f`/`--foreground` bleibt im Vordergrund (systemd, Fehlersuche); `--log DATEI` wählt die Logdatei, daneben liegt `elager.pid`.
- Linux/macOS: sauberes Beenden auch per `SIGTERM` (`kill <PID>`); `elager.pid` wird beim Beenden entfernt. Antwortet der Server nicht, wird der Hintergrundprozess wieder beendet.

### 2026-12-03 – Stückliste: Abgleich nach Wert und Gehäuse (PR `feat/bom-abgleich-werte`)

- Werte werden als elektrische Größen verglichen: KiCad `33k`, `4k7`, `3p3`, `10 uF / 50V` finden EleLa-Bauteile wie `R 33 KOhm`, `R 4,7 KOhm`, `100nF`. Die Art (Ω/F/H) kommt aus Einheit, Bezeichner (R/C/L) oder Kategorie; ein 33-pF-Kondensator trifft also nie den 33-kΩ-Widerstand, Potis (RV) keine Widerstände.
- Gehäuse werden wortweise verglichen: `R_Axial_DIN0207_…` ↔ `0207`, `DIP-8_W7.62mm` ↔ `DIP 8`, `SOIC-8` ↔ `SO 08`, `TO-92_Wide` ↔ `TO-92`.
- Gibt es das Bauteil, aber nicht im passenden Gehäuse, wird das Bauteil zugeordnet und als „Wert (Gehäuse fehlt)“ markiert (in der Vorschau gelb). Bei mehreren Treffern gewinnt die Variante im passenden Gehäuse mit dem meisten Bestand; ohne passendes Gehäuse bleibt die Zeile bei mehreren Kandidaten lieber leer als falsch.
- Nie als Widerstand/Kondensator verwendet: Potis, Trimmer, NTC/PTC, Fotowiderstände, Shunts, Arrays (`RN`, `R_Array_…`). `M` ist Mega, `m` Milli (`4M7`, `10mH`), `MHz` ist kein Wert. Werte mit Zusatz (`100n 50V`, `4k7 5%`, `0R`) werden erkannt.
- Teilenummern werden auch gegen Variantennamen verglichen (`BC547B`).

## [0.1.0] – 2026-12-03

Erste Veröffentlichung. Programmdateien für Linux (x86_64) und Windows (x86_64); macOS folgt.

### 2026-12-03 – Release 0.1.0 (PR `release/v0.1.0`)

- Versionsstand 0.1.0 festgelegt, Changelog-Abschnitt für die Veröffentlichung.

### 2026-12-03 – SPDX-Kennungen (PR `feat/kicad-schaltplan-stueckliste`)

- Alle Quelldateien (Rust, Svelte, JavaScript, CSS, HTML, `Cargo.toml`) tragen einen SPDX-Kopf: `SPDX-FileCopyrightText: 2026 ElageR contributors` und `SPDX-License-Identifier: AGPL-3.0-only`.
- `REUSE.toml` versieht Dateien ohne Kommentarmöglichkeit (JSON, Lock-Dateien, Markdown, `.gitignore`, Bilder/Schriften) mit denselben Angaben.
- Lizenztext zusätzlich unter `LICENSES/AGPL-3.0-only.txt` (REUSE-Konvention); `LICENSE` bleibt unverändert.
- EleLa-Schema (`reference/elela_v4_schema_sqlite.sql`) als Fremdwerk von EleLa (MMVisual) unter AGPL-3.0-or-later ausgewiesen (`REUSE.toml`, `LICENSES/AGPL-3.0-or-later.txt`).

### 2026-12-03 – Stückliste direkt aus dem KiCad-Schaltplan (PR `feat/kicad-schaltplan-stueckliste`)

- Stücklisten-Import liest `.kicad_sch` (KiCad 6–10) direkt – kein CSV-Export aus KiCad mehr nötig. Quellen: Schaltplan im Projektordner (mit allen Unterplänen), hochgeladene Datei (nur Hauptplan) oder wie bisher CSV/TSV.
- Mehrteilige Bauteile (U1A/U1B) zählen einmal, mehrfach verwendete Unterpläne liefern je Instanz eine Position (R10, R20 …); Versorgungssymbole fallen weg; „nicht bestücken“ (DNP) und nicht annotierte Bauteile werden als Hinweis gemeldet, fehlende Unterpläne ebenso.
- Gleiche Bauteile werden zusammengefasst und einmal mit dem Lager abgeglichen; Positionen werden natürlich sortiert (C2 vor C10) – gilt auch für den CSV-Import.
- KI-Schnittstelle: `import_bom` nimmt alternativ `schematic` (Pfad, z. B. aus `project_files`).
- Referenzen werden wie in KiCad über den Blattpfad aufgelöst (KiCad 7+: `instances`, KiCad 6: `symbol_instances`) – unabhängig vom gespeicherten Projektnamen, auch bei umbenannten Dateien. Abgeglichen mit `kicad-cli` an acht echten Projekten: identische Bauteillisten.
- „Nicht bestücken“ / „nicht in Stückliste“ an einem Unterplan-Blatt gilt für alles darunter. Unterpläne werden neben dem verweisenden Blatt und im Projektordner gesucht, nur innerhalb der freigegebenen Ordner.
- Schutz gegen fehlerhafte oder böswillige Dateien: je Schaltplan max. 6 MB, zusammen max. 20 MB, Verschachtelungstiefe begrenzt, zyklische Unterpläne werden erkannt, höchstens zwei Importe gleichzeitig; Eingabefehler kommen als 400 statt 500 zurück.
- Gleiche Referenz mit unterschiedlichen Werten wird gemeldet. Bezeichner wie `SW1-4` bleiben beim Schaltplan-Import unverändert. Wird mehr als eine Quelle geschickt, lehnt der Server ab.
- Import-Dialog beginnt bei jedem Öffnen leer; eine hochgeladene Datei überschreibt nicht mehr den eingefügten CSV-Text.
- Lizenz: ElageR steht jetzt unter **AGPL-3.0-only** (vorher MIT), weil KiCad-Dateien mit `konnect-sexp` aus Konnect gelesen werden.

### 2026-12-03 – PostgreSQL: leere Felder; Bereich für `claude mcp add` (PR `feat/mcp-scope`)

- **Behoben:** Auf PostgreSQL schlug das Speichern fehl, wenn ein Zahlen-, Datums- oder Auswahlfeld leer war (z. B. „Neues Projekt“ ohne Kunde: `column "adr_id" is of type integer but expression is of type text`). Leere Werte werden jetzt mit dem Typ der Spalte als NULL übergeben.
- KI-Schnittstelle: Auswahl, wo Claude Code den Server einträgt – nur dieser Ordner (`--scope local`), benutzerweit (`user`) oder projektweit in `.mcp.json` (`project`; der Token steht dort als `${ELAGER_TOKEN}`, nicht im Klartext). Die Wahl wird im Browser gespeichert.
- BACKLOG #14: Projekt-Firmware (Ordner/Git-Repository).

### 2026-12-03 – Projektunterlagen: Dokumente, Bilder, Projektordner mit KiCad und Gerber (PR `feat/projektunterlagen`)

- Projektseite mit Reitern **Stückliste | Dokumente | Bilder | Projektordner**.
- Dokumente (`projektdoku`): Bezeichnung, Thema, Version/Revision, Bearbeiter, Datum, PDF und Dokument; anlegen, bearbeiten, löschen (wie EleLa mit `IDGUID`/`AendDatum`).
- Bilder: Projektbild und weitere Bilder des Projekts (`foto` mit `ID_ID` = Projektbild).
- Projektordner (`projekt.Handbuch`, `($P)` aus Parameter „VerzProjekt“): Ordner durchblättern, Filter **PDF / KiCad / Gerber / Bilder / 3D-CAD / Dokumente** (rekursiv), Ordner als ZIP herunterladen – Gerber-Ordner mit einem Klick für den Leiterplattenfertiger.
- Dateizugriff nur, wenn der Server mit `--doc-root DIR` gestartet wird; Windows-Pfade aus EleLa werden mit `--path-map VON=NACH` übersetzt (z. B. `\\PDC\Users=/mnt/pdc`). Pfade außerhalb der Freigaben – auch über `..` oder Symlinks – werden abgewiesen; HTML/SVG u. ä. nur als Download, damit keine Skripte im Ursprung der GUI laufen.
- Datenblatt- und Dokumentpfade (`DocLink`) öffnen sich direkt, sobald der Dateizugriff eingerichtet ist (BACKLOG #10).
- Bild- und Dateilinks tragen einen eigenen Nur-Lese-Schlüssel (bei jedem Start neu) statt des API-Tokens – Links im Browserverlauf erlauben keine Änderungen. Dateien werden gestreamt, höchstens zwei ZIPs gleichzeitig; versteckte Dateien (`.git`, `.ssh`, `.env` …) werden nie ausgeliefert; Symlink-Schleifen werden erkannt.
- Pfadzuordnung: Umlaute an der Präfixgrenze (z. B. `H:\Ändern`) führten zum Absturz – behoben; Präfixe gelten nur bis zur Ordnergrenze; ist `($P)` in EleLa leer, greift `--path-map "($P)=/srv/projekte"`.
- Gelöschte Projektdokumente werden wie in EleLa nur als `Geloescht` markiert.
- KI-Schnittstelle: `get_project` liefert Dokumente und Bilder mit; neue Werkzeuge `project_files` (Dateien im Projektordner nach Art) und `read_file` (Textinhalt, z. B. KiCad-Schaltplan oder Gerber, max. 512 KiB).

### 2026-12-03 – Schutz vor Zugriffen fremder Webseiten (PR `fix/cors`)

- Permissive CORS entfernt: Bisher konnte jede im Browser geöffnete Webseite über `localhost:8484` Daten lesen und Lager buchen. Die GUI kommt vom selben Ursprung und braucht kein CORS.
- Origin-/Host-Prüfung für `/api` und `/mcp` (MCP-Spezifikation): fremde `Origin` → 403; bei Bindung an Loopback zusätzlich nur Loopback-Hostnamen – echte IP-Adressen oder `localhost`, nicht etwa `127.evil.com` (schützt vor DNS-Rebinding). Werkzeuge ohne `Origin` (Claude Code, curl) und der Vite-Dev-Server funktionieren weiter.

### 2026-12-03 – Pfad zur EleLa.ini als lokale Einstellung (PR `feat/ini-pfad-einstellung`)

- Einstellungen: Feld „Pfad zur EleLa.ini“, im Browser gespeichert wie Name und Sprache; leer = die INI, mit der der Server läuft.
- `/api/info` liefert `ini_path` (absolut) und `exe_path`; die KI-Seite setzt beide in die stdio-Konfiguration für Claude Desktop und in einen neuen `claude mcp add … -- elager --ini … mcp`-Befehl ein (sicher gequotet: POSIX-Einfachanführung, Windows-Pfade in doppelten Anführungszeichen). Ist kein Pfad bekannt, weist die Seite auf die Einstellung hin.
- Zusätzlich lokal einstellbar: „Pfad zum Programm elager“, falls Browser und Server auf verschiedenen Rechnern laufen. Windows-Pfade erscheinen ohne `\\?\`-Präfix.

### 2026-12-03 – Bilder mit Vorschau beim Überfahren (PR `feat/bilder-vorschau`)

- Neue Komponente `Photo`: Miniaturbild; beim Überfahren mit der Maus oder Tastaturfokus größere Vorschau neben dem Bild, Klick öffnet das Bild groß. Bilder ohne gespeicherte Daten (nur Dateipfad) blenden sich aus.
- Bilder in Bauteilliste, Bauteildetail (Hauptbild plus Galerie aller Bauteil-, Varianten- und Gehäusebilder), Varianten- und Lagerplatztabelle, Kisteninhalt und Fächer-Raster, Bestellungen, Projekt-Stückliste, Gehäuse und Adressen. Reihenfolge: Bauteil, Variante, Gehäuse.
- API liefert dafür `bauteil_foto_id`, `variante_foto_id`, `gehause_foto_id`; Bilder werden 5 Minuten im Browser zwischengespeichert. Ist ein Bild nicht ladbar, wird das nächste (Variante, Gehäuse) versucht.
- Mit `--token` dürfen Bilder den Token als `?token=` tragen (nur `GET /api/photos/{id}`), da `<img>` keinen Header senden kann.

### 2026-12-03 – Abgleich mit der EleLa-Oberfläche (PR `feat/elela-abgleich`)

- Bauteil-`Info` (in EleLa die wichtigste Kurzbeschreibung, z. B. „SMD 0805 50V Keramik“) in Liste und Detail; Filter und globale Suche durchsuchen `Info` von Bauteil und Variante.
- Varianten ohne Bezeichnung werden wie in EleLa über ihr Gehäuse benannt; Varianten-Dialog um Artikel-Nr. 2 und Info ergänzt.
- Datenblätter (`Handbuch`) sind in EleLa meist Dateipfade (UNC, Laufwerk, SMB): Anzeige des Dateinamens mit „Pfad kopieren“, Link nur bei http(s).
- Lagerplatz-Dialog: Fachposition X/Y/Z, Bezeichnung und Barcode editierbar – damit füllt sich das Fächer-Raster auch ohne EleLa (Backlog #8).
- Unbekannte `/api/…`-Pfade liefern 404 als JSON statt der GUI-Seite.

### 2026-12-03 – Preisstaffel korrigiert (PR `fix/preisstaffel`)

- „Ab Menge“ der Lieferantenangebote liegt in `bauteiladr.EPMenge`, nicht in `MengeEP` (belegt am EleLa-Lieferantenreiter und an den Demodaten). Bisher galten alle Staffelpreise schon ab 1 Stück, sodass Bestellungen den günstigsten Großmengenpreis bekamen.
- `EPreis` wird aus `EPreisM / MengeEP` berechnet; MCP-Werkzeug `add_supplier_offer` schreibt `from_quantity` nach `EPMenge`.
- Lieferanten-Dialog der GUI mit den EleLa-Feldern: E-Preis je Menge, Menge je E-Preis, E-Preis (VPE), Ab Menge, VPE, Stückelung, Rabatt.
- Staffel zählt in Bestelleinheiten (VPE), wie `EPreis` und `bestellen.Menge`; Angebote verschiedener Lieferanten werden über den Stückpreis verglichen (bisher Preis je Packung). „Fehlteile bestellen“ wählt den Lieferanten über die Stückzahl und bestellt dessen Packungen.
- `EPreis` wird auch dann aus `EPreisM / MengeEP` berechnet, wenn die GUI ein leeres Preisfeld mitschickt oder nur einer der beiden Werte geändert wird (Rest aus dem gespeicherten Satz).
- Hinweis: Angebote, die mit früheren ElageR-Testständen über MCP `add_supplier_offer` angelegt wurden, tragen die Staffel in `MengeEP`. Produktivdaten sind nicht betroffen (ElageR war noch nicht im Einsatz).
- Datenmodell-Dokumentation entsprechend berichtigt; Unit-Tests für Staffel, VPE-Vergleich und Preisberechnung.

### 2026-12-03 – Web-Oberfläche (direkt committet, vor Einführung des PR-Workflows)

- Svelte-5-GUI, ins Programm eingebettet: Übersicht, Bauteile (Typbaum, Liste, Detail mit Varianten, Lagerplätzen, Lieferanten, Bewegungen, Verwendung, Änderungsprotokoll), Lager mit Fächer-Raster, Bestellungen nach Lieferant mit Einlagern, Projekte mit Verfügbarkeitsprüfung, Produktion, Fehlteilbestellung und KiCad-BOM-Import, Adressen/Gehäuse/Wissen, KI-Seite mit MCP-Konfiguration, Einstellungen.
- Lokalisierung EN (Standard), DE, FR, ES, PT.
- README für ElageR neu geschrieben.

### 2026-12-03 – Fundament (direkt committet, vor Einführung des PR-Workflows)

- Rust-Kern mit Datenbankschicht für SQLite, PostgreSQL und MySQL/MariaDB auf dem unveränderten EleLa-V4.2-Schema; Verbindung direkt aus `EleLa.ini` (Drop-in-Betrieb).
- EleLa-konforme Schreibweise: `IDGUID`, `IDGUIDT` (Delphi-TDateTime), `AendDatum`, Lagerjournal `bauteilbewegung` (PMMenge/Menge).
- Fachlogik: Bauteile/Varianten/Typbaum, Lagerbuchung, Inventur, Umlagerung, Bestellwesen inkl. Einlagern mit VPE und gewichtetem E-Preis, Projekte mit Bedarfsprüfung, Produktionsbuchung, Fehlteile bestellen, KiCad-BOM-Import, globale Suche.
- DDL-Erweiterung (`elager db install|uninstall|ddl`): Trigger für Zeitstempel/Benutzer und Audit-Tabelle `elager_audit`, additiv und entfernbar.
- REST-API für die GUI und KI-Schnittstelle (MCP) über HTTP (`/mcp`) und stdio (`elager mcp`) mit 29 Werkzeugen; KI-Buchungen laufen unter eigenem Benutzernamen, optional schreibgeschützt (`--ai-readonly`), optionaler Bearer-Token.
- Dokumentation des Datenmodells in `docs/DATENMODELL.md`, Backlog in `BACKLOG.md`.
