<p align="center">
  <img src="../assets/mark.svg" width="104" alt="RBay">
</p>

# RBay

[English](README.en.md) · [简体中文](../README.md) · [繁體中文](README.zh-Hant.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · **Deutsch** · [Español](README.es.md) · [Français](README.fr.md) · [Italiano](README.it.md) · [Nederlands](README.nl.md) · [Polski](README.pl.md) · [Português (Brasil)](README.pt-BR.md) · [Русский](README.ru.md)

RBay ist ein in Rust geschriebenes Tool zur Überwachung und Verwaltung von NAS-Systemen. Der native macOS-Client nutzt GPUI und zeigt CPU- und Speicherauslastung, Datenträgeraktivität, Netzwerkverkehr und den Status von Docker-Containern in Echtzeit an. Der Agent läuft unter Linux oder macOS und hat standardmäßig nur Lesezugriff. Für die Offline-Demo brauchst du weder ein Cloud-Konto noch einen Agenten.

## Drei Startarten

### 1. Offline-Demo und Build auf dem Mac

Wenn bereits ein Mac-App-Paket vorliegt, öffne **RBay.app** per Doppelklick. Für den Build aus dem Quellcode auf einem Mac mit Xcode und Rust stable:

```sh
./scripts/build.sh
open dist/RBay.app
```

Standardmäßig erscheint der virtuelle Host **Atlas**. Alle Werte werden lokal simuliert; die Demo sendet keine Anfragen an entfernte Hosts und bindet keine Freigaben ein. Nach jedem Neustart startet die App wieder im Demo-Modus. Das Paket wird für die lokale Architektur gebaut, lokal ad-hoc signiert und ist nicht von Apple notarisiert.

### 2. Echte Daten lokal auf dem Mac testen

Im Projektstammverzeichnis ausführen:

```sh
./scripts/try-local.sh
```

Das Skript baut fehlende Binärdateien für Client und Agent, erzeugt ein Einmal-Token, startet den lokalen Agent und verbindet die App. Beim Schließen des Fensters beendet sich der temporäre Agent automatisch; es wird kein Systemdienst installiert. Bei Portkonflikten lässt sich der Port über `RBAY_PORT=18791 ./scripts/try-local.sh` ändern.

### 3. Eigenes Linux-NAS verbinden

1. Der Ziel-Host muss eigenständige Linux-Binärdateien ausführen können und per SSH erreichbar sein. Reine SMB-Freigaben oder Hersteller-Weboberflächen liefern keine Metriken. Nutze das passende `rbay-agent`-Paket für die Architektur oder baue es aus dem Quellcode:
   ```sh
   cargo build --release --locked --manifest-path agent/Cargo.toml
   ```
2. Erzeuge auf dem Host ein zufälliges Token (z. B. 48 alphanumerische Zeichen aus einem Passwortmanager; erlaubt sind 24 bis 1024 ASCII-Zeichen ohne Leerzeichen). Lies das Token in Bash ohne Echo ein und starte den Agent:
   ```bash
   read -rsp 'RBay token: ' RBAY_TOKEN; echo
   export RBAY_TOKEN
   ./agent/target/release/rbay-agent
   ```
   Bei einem vorkompilierten Linux-Paket wechsle in den entpackten Ordner und ersetze die letzte Zeile durch `./rbay-agent`. Der Agent lauscht ausschließlich auf `127.0.0.1` (Standardport `8791`).
3. Öffne auf dem Mac ein neues Terminal, passe Benutzername und Adresse an und lasse den SSH-Tunnel aktiv:
   ```sh
   ssh -N -o ExitOnForwardFailure=yes -L 127.0.0.1:8791:127.0.0.1:8791 user@nas.example.org
   ```
4. Öffne RBay, klicke auf **Gerät verbinden → Gerät hinzufügen**, belasse den Modus `RBay Agent` sowie `http://127.0.0.1:8791`, gib das Token ein und klicke auf **Prüfen & verbinden**. Wähle für weitere Hosts jeweils einen eigenen lokalen Port oder nutze einen eigenen HTTPS-Reverse-Proxy.

## Ansichten und Tastenkürzel

| Kürzel | Ansicht | Funktion |
| --- | --- | --- |
| ⌘1 | Übersicht | CPU, Arbeitsspeicher, Temperaturen und Datenträger-I/O. Klick auf Karten zeigt einzelne Kerne sowie 5-Min.-, 15-Min.- und 1-Std.-Verläufe |
| ⌘2 | Speicher | Belegter Speicher von Systemvolume und Mounts; im Modus „Kompatibles Portal“ zusätzlich Speicherpools und Datasets |
| ⌘3 | Netzwerk | Aktuelle Raten sowie stündliche, tägliche und monatliche Summen. Der Agent zählt in UTC ohne Trennung nach Internet/LAN |
| ⌘4 | Docker-Container | Filter nach Zustand und Ansicht des Images. Erfordert auf dem Host ausdrücklich `RBAY_DOCKER=1`; RBay erhöht keine Rechte |
| ⌘5 | Freigaben | Übergibt selbst hinzugefügte SMB-Pfade zum Öffnen an den Finder; verwaltet keine Zugangsdaten oder Dateioperationen |
| ⌘6 | Dienste | Öffnet eigene HTTPS-Schnelllinks und HTTPS-Dienste derselben Herkunft im Browser |
| ⌘7 | Geräte & Verbindung | Hosts hinzufügen, wechseln, bearbeiten, entfernen, neu verbinden oder zur Demo zurückkehren |

Weitere Kürzel: `⌘R` manuell aktualisieren, `⇧⌘P` Auto-Aktualisierung pausieren/fortsetzen, `⌘W` Fenster schließen / beenden. Fehlende Sensoren erscheinen als „—“. Verlaufs- und Verkehrsdaten liegen nur im Arbeitsspeicher des Agents und beginnen nach einem Neustart neu. Live-Raten aktualisieren sich etwa alle 2 Sekunden, Speicherkapazitäten können bis zu einer Minute verzögert sein. Volumes können sich dieselbe physische Platte teilen und sollten nicht addiert werden.

**Webkonsole, Dateien und Speicher:** Starte den Agenten mit `RBAY_WEB=1`. Öffne `http://127.0.0.1:8791/console/` lokal oder über den SSH-Tunnel und gib dasselbe Token ein. Der Dateizugriff ist standardmäßig deaktiviert. Setze `RBAY_FILES_ROOT` auf den absoluten Pfad eines vorhandenen, eigens dafür vorgesehenen Ordners, um Dateien anzusehen und herunterzuladen. Mit `RBAY_FILES_WRITE=1` dürfen alle Personen mit dem Administrator-Token Dateien hochladen, Ordner anlegen, Einträge umbenennen, in den Papierkorb verschieben und wiederherstellen sowie Warnschwelle und Speicherreserve ändern. Docker-Rechte werden separat vergeben.

**Optionale Containerverwaltung:** Prüfe den Docker-Kontext und `DOCKER_HOST`. Starte den Agenten mit `RBAY_DOCKER=1` und `RBAY_MANAGE=containers`. Wer das Administrator-Token hat, kann dann alle verwaltbaren Container der Liste starten, stoppen und neu starten. Klappe dazu die Zeile auf. Vor dem Stoppen oder Neustart fragt der Client nach. Der Agent verweigert das Stoppen und Neustarten von Containern mit `--rm`, da Docker sie sonst löschen würde. Entferne `RBAY_MANAGE` und starte den Agenten neu, um nur Lesezugriff zu gewähren. Demo und Portal bleiben schreibgeschützt.

## Mehrere Speicherpools und RBay OS

Aktiviere `RBAY_WEB=1` und gib mit `RBAY_SITE` anstelle von `RBAY_FILES_ROOT` ein privates Verzeichnis mit `pools.json` an. Jeder Pool verwendet ein bestehendes Verzeichnis oder einen Einhängepunkt. Auf dem Mac erreichst du **Mitglieder** und **Netzwerkfreigaben** über die Dateifreigaben. Mitglieder melden sich mit eigenen Tokens an der Webkonsole an und haben nur die für den jeweiligen Pool gewährten Dateirechte. Die erzeugten SMB/NFS-Konfigurationen sind Entwürfe. Prüfe sie und wende sie manuell auf dem Server an.

Starte auf dem Mac `RBay Console.command`, um `Team` (Lesen und Schreiben) und `Archive` (nur Lesen) auszuprobieren. `os/IMAGE.md` beschreibt bootfähige virtuelle Festplattenabbilder auf Basis von Debian 13 für ARM64 und amd64. Installation, Aktualisierung, Rollback und Wiederherstellung sind in `os/INSTALL.md` beschrieben.

Installations-ISO für echte Hardware: AMD64 (BIOS/UEFI) oder ARM64 (UEFI). Ziel manuell auswählen und vorher alle Daten sichern. [ISO · 简体中文](../os/iso/README.md)

## Sprache der Oberfläche

Die Oberflächensprache lässt sich jederzeit in der Seitenleiste unter **Sprache** oder über das Menü **Language** umschalten. Verfügbar sind **Systemsprache** sowie 13 regionale Sprachoptionen; die Auswahl wirkt sofort und wird lokal auf dem Mac gespeichert. Für einen einzelnen Start lässt sich die Sprache per Parameter überschreiben:

```sh
dist/RBay.app/Contents/MacOS/RBay --lang de
```

## Datenschutz, Daten und Verbindungen

- Auf dem Mac werden ausschließlich Gerätename, Adresse, Verbindungsmodus, SMB-Pfade und Dienst-Links in `~/Library/Application Support/RBay/servers.json` gespeichert. Trage dort keine Geheimnisse ein. Das Zugriffstoken verbleibt nur im Arbeitsspeicher der laufenden Sitzung und muss nach einem Neustart erneut eingegeben werden. Das Entfernen eines Geräts ändert nur die lokale Mac-Konfiguration.
- Außerhalb von Loopback-IPs akzeptiert der Client ausschließlich HTTPS und folgt keinen Weiterleitungen. Beispiele: `smb://nas.local/Shared`, `https://photos.example.org` (mehrere Einträge mit Komma trennen; ohne Zugangsdaten, Abfrageparameter oder Fragmente).
- Der Modus **Kompatibles Portal** richtet sich an schreibgeschützte HTTPS-Dienste mit demselben JSON-Protokoll, deren Zugriff über Netzwerk oder Reverse-Proxy abgesichert ist. Dabei wird kein Token gesendet; Verkehr wird getrennt nach Internet und LAN mit den Zeitangaben des Portals angezeigt. Details zu Endpunkten und Feldern stehen in der [Agent-Dokumentation](../agent/README.md) und im [Datenmodell](../src/model.rs).
- Bei Zeitüberschreitungen den SSH-Tunnel prüfen. Bei veralteten Messwerten den Agent sowie die Systemuhren beider Geräte kontrollieren. Im Offline-Demo-Modus keine simulierten Werte für echte Diagnosen verwenden.

## Entwicklung, Prüfung und lokales Paketieren

Mac-Client und Agent verwalten ihre Abhängigkeiten getrennt mit eigenen Lockfiles. Unter Linux wird nur `agent/` benötigt (keine Grafikbibliotheken). Auf dem Mac im Stammverzeichnis ausführen:

```sh
./scripts/check.sh
./scripts/build.sh
./scripts/build-agent.sh
dist/RBay.app/Contents/MacOS/RBay --probe
./scripts/try-local.sh --probe
```

Der erste `--probe`-Lauf prüft die Offline-Demo, der zweite startet einen lokalen Agent. Gegen einen laufenden Agent zunächst `RBAY_TOKEN` in der Umgebung setzen und `--probe --url http://127.0.0.1:8791` übergeben. Exit-Code `1` steht für eine fehlgeschlagene Prüfung, `2` für ungültige Parameter.

Für lokale Pakete in einem sauberen Git-Checkout mit Python 3.11+ ausführen: `python3 scripts/package.py`. Das Skript exportiert ein Quellarchiv ohne Git-Historie, erzeugt bei vorhandenen Builds ein Mac-Archiv sowie Linux-Archive, falls `dist/rbay-agent-linux-{x86_64,aarch64}` vorliegen. Baue vor dem Paketieren alle Binärdateien vom selben Commit neu. Das Skript lädt nichts hoch.

Der eigene Projektcode steht unter der [MIT-Lizenz](../LICENSE); Drittanbieter-Abhängigkeiten behalten ihre jeweiligen Lizenzen.
