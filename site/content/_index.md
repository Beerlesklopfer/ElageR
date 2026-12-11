---
title: "ElageR – Elektronik-Lagerverwaltung für EleLa-Datenbanken"
---

### Debian und Ubuntu (apt)

Paketquelle mit signierten Paketen. Den Schlüssel nach `/etc/apt/keyrings`, die Quelle als `.sources`-Datei eintragen:

```sh
sudo install -d -m 0755 /etc/apt/keyrings
sudo curl -fsSLo /etc/apt/keyrings/elager.gpg https://elager.bernau.family/elager.gpg
sudo curl -fsSLo /etc/apt/sources.list.d/elager.sources https://elager.bernau.family/apt/elager.sources
sudo apt update
sudo apt install elager
```

Die Datei `elager.sources` enthält:

```
Types: deb
URIs: https://elager.bernau.family/apt
Suites: stable
Components: main
Architectures: amd64
Signed-By: /etc/apt/keyrings/elager.gpg
```

### Fedora und RHEL (dnf)

```sh
sudo curl -fsSLo /etc/yum.repos.d/elager.repo https://elager.bernau.family/rpm/elager.repo
sudo dnf install elager
```

Pakete und Paketliste sind signiert (`gpgcheck=1`, `repo_gpgcheck=1`); dnf fragt beim ersten Mal, ob es den Schlüssel von `https://elager.bernau.family/elager.asc` übernehmen soll. Die nginx-Site liegt wie bei Debian unter `/etc/nginx/sites-available/elager.conf`; ein nginx, das nur `conf.d/` liest, braucht dort einen Verweis darauf.

### Paket von Hand

Jedes Release auf GitHub enthält:

- `elager_<version>_amd64.deb` – installieren mit `sudo dpkg -i elager_<version>_amd64.deb`
- `elager-<version>-1.x86_64.rpm`
- `elager-<version>-linux-x86_64.tar.gz` – Programm, README, LICENSE, Changelog, Handbuchseiten (`man/`), Starter und systemd-Dienste (`linux/`)
- `elager-<version>-windows-x86_64-setup.exe` – Installationsprogramm für Windows, und dasselbe Programm als `.zip`
- `SHA256SUMS` – Prüfsummen aller Dateien

Zwischen zwei Versionen kommen Builds vom Zweig `main` zum Release der aktuellen Version dazu: Paketversion `<version>+git<N>.<hash>` (N Commits nach dem Tag), in den Dateinamen `<version>.git<N>.<hash>`, Prüfsummen in `SHA256SUMS-main`. Sie gelten für apt und dnf als neuer als die Version selbst und älter als die nächste; die Paketquellen bieten deshalb immer den neuesten Stand an. `elager --version` nennt dieselbe Version.

Das Debian- und das RPM-Paket bringen `/usr/bin/elager`, die Handbuchseiten, einen Starter im Menü und einen systemd-Benutzerdienst mit. Bei der ersten Installation wird der Dienst für alle Benutzer eingeschaltet; er startet mit der nächsten Anmeldung. Für einen Benutzer abschalten: `systemctl --user mask --now elager`.

### Erster Start

```sh
# neben der EleLa.ini starten – die Verbindung kommt aus der INI
elager                      # läuft im Hintergrund, Oberfläche auf http://127.0.0.1:8484
elager -f                   # im Vordergrund (Strg+C beendet)

# oder mit ausdrücklicher Datenbank
elager --db sqlite:///pfad/EleLa.sq3
elager --db 'postgres://user:pass@host/EleLa'

# neue, leere EleLa-kompatible Datenbank
elager new-db Lager.sq3
```

Nie gegen die Produktivdatenbank ausprobieren – erst auf einer Kopie.

### KI anbinden

```sh
claude mcp add --scope user elager -- /usr/bin/elager --mcp --ini /pfad/EleLa.ini
```

Im Netz spricht ElageR MCP über `http://<host>:8484/mcp`.

### Server hinter nginx

Für einen zentralen Server enthält das Debian-Paket den System-Dienst `elager-server.service` unter dem Benutzer `elager`, die Konfiguration in `/etc/elager`, die Daten in `/var/lib/elager` und eine nginx-Site mit HTTPS. Nichts davon wird automatisch eingeschaltet. Vor dem Freischalten den ersten Administrator anlegen:

```sh
sudo -u elager elager --config /etc/elager/elager.ini user add anna --role admin
```

Die einzelnen Schritte stehen im [README unter „Server hinter nginx“](https://github.com/Beerlesklopfer/ElageR#server-hinter-nginx).
