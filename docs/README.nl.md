<p align="center">
  <img src="../assets/mark.svg" width="104" alt="RBay">
</p>

# RBay

[English](README.en.md) · [简体中文](../README.md) · [繁體中文](README.zh-Hant.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Français](README.fr.md) · [Italiano](README.it.md) · **Nederlands** · [Polski](README.pl.md) · [Português (Brasil)](README.pt-BR.md) · [Русский](README.ru.md)

RBay is een in Rust geschreven hulpmiddel voor het bewaken en beheren van je NAS. De native macOS-client gebruikt GPUI en toont in realtime het CPU- en geheugengebruik, de schijfactiviteit, het netwerkverkeer en de status van Docker-containers. De agent draait op Linux of macOS en heeft standaard alleen leesrechten. Voor de offline demo heb je geen cloudaccount of agent nodig.

## Drie manieren om te starten

### 1. Offline demo en bouwen op Mac

Als je al een Mac-appbundel hebt, dubbelklik dan op **RBay.app**. Om zelf vanaf de broncode te bouwen op een Mac met Xcode en Rust stable:

```sh
./scripts/build.sh
open dist/RBay.app
```

Standaard toont de app de virtuele host **Atlas**. Alle waarden worden lokaal gesimuleerd; de demo maakt geen verbinding met externe hosts en koppelt geen gedeelde mappen. Bij opnieuw openen start de app weer in de demo. De build is gericht op je eigen architectuur, lokaal ad-hoc ondertekend en niet door Apple genotariseerd.

### 2. Echte gegevens bekijken op je Mac

Voer in de hoofdmap van de broncode uit:

```sh
./scripts/try-local.sh
```

Het script bouwt ontbrekende binaries voor client en agent, maakt een eenmalig token aan, start de lokale agent en maakt verbinding. Zodra je het venster sluit, stopt de tijdelijke agent vanzelf; er wordt geen systeemservice geïnstalleerd. Bij een poortconflict kun je `RBAY_PORT=18791 ./scripts/try-local.sh` gebruiken.

### 3. Je eigen Linux-NAS verbinden

1. Zorg dat de host zelfstandige Linux-programma's kan uitvoeren en via SSH bereikbaar is. Gewone SMB-mappen of webinterfaces van fabrikanten leveren geen metingen aan. Gebruik `rbay-agent` voor de juiste architectuur of bouw vanuit de broncode:
   ```sh
   cargo build --release --locked --manifest-path agent/Cargo.toml
   ```
2. Maak een willekeurig token aan (bijv. 48 alfanumerieke tekens uit een wachtwoordbeheerder; toegestaan zijn 24 tot 1024 ASCII-tekens zonder spaties). Lees het token zonder weergave in Bash in en start de agent:
   ```bash
   read -rsp 'RBay token: ' RBAY_TOKEN; echo
   export RBAY_TOKEN
   ./agent/target/release/rbay-agent
   ```
   Gebruik je een voorgebouwd Linux-pakket, ga dan naar de uitgepakte map en vervang de laatste regel door `./rbay-agent`. De agent luistert uitsluitend op `127.0.0.1` (standaardpoort `8791`).
3. Open op je Mac een nieuw terminalvenster, vul je SSH-gebruikersnaam en adres in en houd de sessie open:
   ```sh
   ssh -N -o ExitOnForwardFailure=yes -L 127.0.0.1:8791:127.0.0.1:8791 user@nas.example.org
   ```
4. Open RBay, klik op **Apparaat verbinden → Apparaat toevoegen**, laat de modus `RBay Agent` en `http://127.0.0.1:8791` staan, vul het token in en klik op **Verifiëren en verbinden**. Kies voor elke extra host een eigen lokale poort of gebruik een eigen HTTPS-reverse-proxy.

## Overzicht en sneltoetsen

| Sneltoets | Pagina | Functie |
| --- | --- | --- |
| ⌘1 | Overzicht | CPU, geheugen, temperaturen en schijf-I/O. Klik op een kaart voor belasting per core en 5 min / 15 min / 1 u geschiedenis |
| ⌘2 | Opslag | Gebruikte ruimte van systeemvolume en koppelpunten; in de modus Compatibel portaal ook opslagpools en datasets |
| ⌘3 | Netwerk | Snelheid en totalen per uur, dag en maand. De agent telt in UTC zonder splitsing tussen internet en LAN |
| ⌘4 | Docker-containers | Filter op status en bekijk de imagenaam. Vereist expliciet `RBAY_DOCKER=1` op de host; RBay vraagt geen extra rechten aan |
| ⌘5 | Gedeelde mappen | Geeft zelf toegevoegde SMB-paden door aan Finder; beheert geen inloggegevens of bestandsacties |
| ⌘6 | Diensten | Opent eigen HTTPS-snelkoppelingen en HTTPS-diensten van dezelfde oorsprong in de browser |
| ⌘7 | Apparaten | Hosts toevoegen, wisselen, bewerken, verwijderen, opnieuw verbinden of terugkeren naar de demo |

Overige sneltoetsen: `⌘R` handmatig vernieuwen, `⇧⌘P` auto-vernieuwen pauzeren of hervatten, `⌘W` venster sluiten / afsluiten. Ontbrekende sensoren tonen `—`. Geschiedenis en verkeersstatistieken staan alleen in het geheugen van de agent en worden bij herstart gereset. Live-snelheden verversen elke ~2 seconden; opslagcapaciteit kan tot een minuut achterlopen. Tel volumes die mogelijk dezelfde schijf delen niet bij elkaar op.

**Webconsole, bestanden en opslag:** Start de agent met `RBAY_WEB=1`, open `http://127.0.0.1:8791/console/` lokaal of via de SSH-tunnel en voer hetzelfde token in. Bestandstoegang staat standaard uit. Stel `RBAY_FILES_ROOT` in op het absolute pad van een bestaande, speciaal hiervoor bestemde map om bestanden te bekijken en te downloaden. Met `RBAY_FILES_WRITE=1` kan iedereen met het beheerderstoken ook bestanden uploaden, mappen maken, items hernoemen, naar de prullenbak verplaatsen en terugzetten, en de waarschuwingsdrempel en de vrije ruimte die gereserveerd blijft aanpassen. Docker-rechten staan hier los van.

**Optioneel containerbeheer:** Controleer de Docker-context en `DOCKER_HOST`. Start de agent met zowel `RBAY_DOCKER=1` als `RBAY_MANAGE=containers`. Iedereen met het beheerderstoken kan dan alle beheerbare containers in de lijst starten, stoppen of herstarten. Klap een rij open voor de acties. De client vraagt om bevestiging bij stoppen of herstarten. De agent weigert containers met `--rm` te stoppen of te herstarten omdat Docker ze dan zou verwijderen. Verwijder `RBAY_MANAGE` en herstart de agent om terug te gaan naar alleen-lezen. De demo en het portaal blijven alleen-lezen.

## Meerdere opslagpools en RBay OS

Activeer `RBAY_WEB=1` en gebruik `RBAY_SITE` in plaats van `RBAY_FILES_ROOT` voor de privémap met `pools.json`. Elke pool gebruikt een bestaande map of een bestaand koppelpunt. Open op de Mac **Leden** of **Netwerkshares** via de gedeelde bestanden. Leden melden zich met een eigen token aan bij de webconsole en hebben alleen de bestandsrechten die per pool zijn toegekend. SMB/NFS-regels leveren conceptconfiguraties op die je zelf controleert en toepast op de server.

Start op de Mac `RBay Console.command` om `Team` (lezen en schrijven) en `Archive` (alleen lezen) te proberen. Zie `os/IMAGE.md` voor opstartbare virtuele schijfkopieën op basis van Debian 13 voor ARM64 en amd64 en `os/INSTALL.md` voor installatie, upgrades, terugdraaien en herstel.

Gebruik op een fysieke machine de installatie-ISO voor AMD64 (BIOS/UEFI) of ARM64 (UEFI). Maak eerst een back-up en bevestig de doelschijf handmatig. [ISO · 简体中文](../os/iso/README.md)

## Interfacetaal

Je kunt de taal op elk moment wijzigen via **Taal** in de zijbalk of het menu **Language**. De app ondersteunt **Volg systeem** plus 13 regionale taalopties; de keuze werkt direct en wordt op deze Mac opgeslagen. Voor één enkele start kun je de taal forceren met:

```sh
dist/RBay.app/Contents/MacOS/RBay --lang nl
```

## Privacy, gegevens en verbindingen

- Op de Mac worden alleen apparaatnaam, adres, verbindingsmodus, SMB-paden en dienstenlinks opgeslagen in `~/Library/Application Support/RBay/servers.json`. Zet geen geheimen in deze velden. Het toegangstoken blijft alleen in het geheugen van de huidige sessie en moet na herstart opnieuw worden ingevoerd. Een apparaat verwijderen past alleen de lokale Mac-configuratie aan.
- Buiten loopback-IP's wordt alleen HTTPS geaccepteerd en volgt de client geen omleidingen. Voorbeelden: `smb://nas.local/Shared`, `https://photos.example.org` (scheid meerdere adressen met komma's; zonder inloggegevens, queryparameters of fragmenten).
- **Compatibel portaal** is bedoeld voor alleen-lezen HTTPS-diensten met hetzelfde JSON-protocol waarbij toegang via netwerk of reverse-proxy wordt beheerd. Er wordt geen token verzonden; verkeer wordt gesplitst in internet en LAN met tijdlabels van het portaal. Zie de [agenthandleiding](../agent/README.md) en het [gegevensmodel](../src/model.rs) voor velden en eindpunten.
- Controleer bij time-outs je SSH-tunnel. Controleer bij verouderde metingen de agent en systeemklokken op beide machines. Gebruik gesimuleerde demowaarden niet voor echte diagnose.

## Ontwikkeling, verificatie en lokaal verpakken

De Mac-client en de agent vergrendelen hun afhankelijkheden afzonderlijk. Op Linux hoef je alleen in `agent/` te bouwen en testen, zonder grafische bibliotheken. Op Mac vanaf de hoofdmap:

```sh
./scripts/check.sh
./scripts/build.sh
./scripts/build-agent.sh
dist/RBay.app/Contents/MacOS/RBay --probe
./scripts/try-local.sh --probe
```

De eerste `--probe` controleert de offline demo; de tweede start een echte lokale agent. Stel voor een bestaande agent eerst `RBAY_TOKEN` in en geef `--probe --url http://127.0.0.1:8791` mee. Exitcode `1` betekent een mislukte probe, `2` betekent ongeldige argumenten.

Voor lokaal verpakken in een schone Git-checkout met Python 3.11+: voer `python3 scripts/package.py` uit. Het script exporteert een bronarchief zonder Git-geschiedenis, maakt bij aanwezige builds een Mac-pakket en verpakt Linux-versies zodra `dist/rbay-agent-linux-{x86_64,aarch64}` aanwezig zijn. Bouw eerst alle onderdelen vanaf dezelfde commit opnieuw. Het script uploadt niets.

De broncode van dit project valt onder de [MIT-licentie](../LICENSE); afhankelijkheden van derden behouden hun eigen licenties.
