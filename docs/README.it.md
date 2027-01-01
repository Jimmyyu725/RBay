<p align="center">
  <img src="../assets/mark.svg" width="104" alt="RBay">
</p>

# RBay

[English](README.en.md) · [简体中文](../README.md) · [繁體中文](README.zh-Hant.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Français](README.fr.md) · **Italiano** · [Nederlands](README.nl.md) · [Polski](README.pl.md) · [Português (Brasil)](README.pt-BR.md) · [Русский](README.ru.md)

RBay è uno strumento di monitoraggio e gestione dei NAS scritto in Rust. Il client nativo per macOS usa GPUI per mostrare in tempo reale l’utilizzo di CPU e memoria, l’attività dei dischi, il traffico di rete e lo stato dei container Docker. L’agente funziona su Linux e macOS ed è in sola lettura per impostazione predefinita. Per provare la demo offline non servono né un account cloud né un agente.

## Tre modi per iniziare

### 1. Provare solo l’interfaccia (demo offline)

Se hai già il pacchetto dell’app, fai doppio clic su **RBay.app**. Per compilare dai sorgenti su un Mac con Xcode e Rust stable:

```sh
./scripts/build.sh
open dist/RBay.app
```

Per impostazione predefinita viene mostrato l’host virtuale **Atlas**. Le metriche sono generate localmente: la demo non contatta host remoti né monta cartelle condivise, e al riavvio l’app riparte dalla demo. La compilazione è nativa per l’architettura locale con firma ad hoc, senza notarizzazione Apple.

### 2. Vedere dati reali sul proprio Mac

Dalla radice dei sorgenti esegui:

```sh
./scripts/try-local.sh
```

Lo script compila client e agente se mancano i binari, genera un token monouso, avvia l’agente locale e apre la connessione. Alla chiusura della finestra l’agente temporaneo termina senza installare servizi di sistema. In caso di conflitto di porta usa `RBAY_PORT=18791 ./scripts/try-local.sh`.

### 3. Connettere il proprio NAS (Linux)

1. Verifica che l’host possa eseguire binari Linux autonomi e disponga di accesso SSH. Un normale indirizzo SMB o il pannello web del produttore non fornisce direttamente metriche di monitoraggio. Usa il binario `rbay-agent` per la tua architettura oppure compilalo dalla radice del progetto:
   ```sh
   cargo build --release --locked --manifest-path agent/Cargo.toml
   ```
2. Prepara un token casuale (ad esempio 48 caratteri alfanumerici da un gestore di password), inseriscilo in Bash senza visualizzarlo e avvia l’agente:
   ```bash
   read -rsp 'RBay token: ' RBAY_TOKEN; echo
   export RBAY_TOKEN
   ./agent/target/release/rbay-agent
   ```
   Se usi un pacchetto Linux precompilato, entra nella cartella estratta e sostituisci l’ultima riga con `./rbay-agent`. Per impostazione predefinita l’agente ascolta solo su `127.0.0.1:8791`.
3. In un nuovo terminale sul Mac avvia un port forwarding SSH locale (sostituendo utente e host) e lascialo attivo:
   ```sh
   ssh -N -o ExitOnForwardFailure=yes -L 127.0.0.1:8791:127.0.0.1:8791 user@nas.example.org
   ```
4. Apri RBay, fai clic su **Connetti dispositivo → Aggiungi dispositivo**, mantieni la modalità `RBay Agent` e `http://127.0.0.1:8791`, inserisci il token e fai clic su **Verifica e connetti**. Per un secondo host scegli una porta locale diversa. In alternativa puoi usare l’indirizzo HTTPS del tuo reverse proxy.

## Lingua dell’interfaccia

Puoi cambiare lingua in qualsiasi momento da **Lingua** nella barra laterale oppure dal menu **Language**. RBay supporta **Segui il sistema** più 13 opzioni regionali; la scelta ha effetto immediato e viene salvata su questo Mac. Per impostare la lingua per un singolo avvio usa `--lang`, ad esempio:

```sh
dist/RBay.app/Contents/MacOS/RBay --lang it
```

## Sezioni e scorciatoie da tastiera

| Scorciatoia | Sezione | Funzionalità |
| --- | --- | --- |
| ⌘1 | Panoramica | CPU, memoria, temperatura e I/O disco. Fai clic su una scheda per il carico per core e la cronologia a 5 min, 15 min e 1 h |
| ⌘2 | Archiviazione | Spazio usato su volume di sistema e volumi montati; la modalità Portale compatibile può includere anche pool e dataset |
| ⌘3 | Rete | Velocità attuale e totali orari, giornalieri e mensili. L’agente conta in UTC senza separare traffico locale ed esterno |
| ⌘4 | Container Docker | Filtro per stato ed espansione dei dettagli immagine. Richiede `RBAY_DOCKER=1` sull’host; nessuna elevazione di privilegi automatica |
| ⌘5 | Condivisioni | Apre i percorsi SMB configurati nel Finder, senza gestire credenziali o operazioni sui file |
| ⌘6 | Servizi | Apre nel browser i collegamenti HTTPS personalizzati e quelli della directory HTTPS con la stessa origine |
| ⌘7 | Dispositivi e connessione | Aggiungere, cambiare, modificare, rimuovere o riconnettere host, oppure tornare alla demo |

Altre scorciatoie: **⌘R** aggiorna manualmente, **⇧⌘P** mette in pausa o riprende l’aggiornamento automatico e **⌘W** chiude l’app. I sensori assenti mostrano `—`. Cronologia e traffico restano nella memoria dell’agente e ripartono da zero al riavvio. Le velocità live si aggiornano ogni ~2 s, mentre la capacità può avere fino a un minuto di ritardo. Volumi diversi possono condividere lo stesso disco fisico: non sommare direttamente i valori mostrati.

**Console web, file e spazio di archiviazione:** Avvia l’agente con `RBAY_WEB=1`, apri `http://127.0.0.1:8791/console/` in locale o tramite il tunnel SSH e inserisci lo stesso token. L’accesso ai file è disattivato per impostazione predefinita. Imposta `RBAY_FILES_ROOT` sul percorso assoluto di una cartella dedicata già esistente per sfogliare e scaricare i file in sola lettura. Con `RBAY_FILES_WRITE=1` chiunque abbia il token di amministratore può anche caricare file, creare cartelle, rinominare elementi, spostarli nel cestino, ripristinarli e regolare la soglia di avviso e la riserva di spazio libero. Le autorizzazioni Docker sono separate.

**Gestione facoltativa dei container:** Verifica il contesto Docker e `DOCKER_HOST`, quindi avvia l’agente con `RBAY_DOCKER=1` e `RBAY_MANAGE=containers`. Chiunque abbia il token di amministratore potrà avviare, arrestare e riavviare qualsiasi container gestibile in elenco. Espandi una riga per vedere le azioni. Il client chiede conferma prima di arrestare o riavviare un container. L’agente rifiuta di arrestare o riavviare quelli con `--rm` perché Docker li eliminerebbe. Rimuovi `RBAY_MANAGE` e riavvia l’agente per tornare alla sola lettura. Demo e portale restano in sola lettura.

## Più pool e RBay OS

Con `RBAY_WEB=1`, imposta `RBAY_SITE` al posto di `RBAY_FILES_ROOT` sulla cartella privata contenente `pools.json`. Ogni pool usa una cartella esistente o un punto di montaggio. Su Mac, apri **Membri** o **Condivisioni di rete** dalla vista dei file condivisi. I membri accedono alla console web con un token personale e possono gestire solo i file consentiti dai permessi di ciascun pool. Le regole SMB/NFS generano bozze di configurazione da verificare e applicare manualmente sul server.

Su Mac, avvia `RBay Console.command` per provare `Team` (lettura e scrittura) e `Archive` (sola lettura). Per creare immagini di disco virtuale avviabili basate su Debian 13 per ARM64 e amd64, vedi `os/IMAGE.md`. Installazione, aggiornamenti, rollback e ripristino sono descritti in `os/INSTALL.md`.

Per un computer fisico, usa la ISO di installazione AMD64 (BIOS/UEFI) o ARM64 (UEFI). Esegui prima un backup e conferma manualmente il disco di destinazione. [ISO · 简体中文](../os/iso/README.md)

## Privacy, dati e sicurezza

- Il Mac salva solo nome dispositivo, indirizzo, modalità di connessione, percorsi SMB e link ai servizi in `~/Library/Application Support/RBay/servers.json`. Non inserire segreti in questi campi. Il token di accesso resta solo in memoria per la sessione corrente e va reinserito al riavvio. Rimuovere un dispositivo modifica solo la configurazione locale sul Mac.
- Oltre agli indirizzi di loopback locali è accettato solo HTTPS e il client non segue i reindirizzamenti. Esempi: `smb://nas.local/Shared` e `https://photos.example.org` (più valori separati da virgola, senza credenziali, parametri di query o frammenti).
- La modalità **Portale compatibile** è destinata solo a servizi HTTPS che implementano lo stesso protocollo JSON con controllo di accesso via rete o reverse proxy; non invia token, separa traffico Internet e LAN e usa le etichette orarie del portale. Dettagli nella [guida dell’agente](../agent/README.md) e nel [modello dati](../src/model.rs).
- In caso di timeout controlla il tunnel SSH o la rete. Se il campionamento risulta scaduto, verifica l’agente e gli orologi di sistema di entrambi i dispositivi. In modalità demo aggiungi o seleziona prima un dispositivo reale.

## Sviluppo, verifica e pacchettizzazione locale

Client Mac e agente bloccano le dipendenze separatamente. Su Linux basta compilare e testare dentro `agent/`, senza librerie grafiche. Su Mac, dalla radice del repository:

```sh
./scripts/check.sh
./scripts/build.sh
./scripts/build-agent.sh
dist/RBay.app/Contents/MacOS/RBay --probe
./scripts/try-local.sh --probe
```

Il primo `--probe` verifica la demo offline; il secondo avvia un vero agente locale. Per interrogare un agente già attivo, esporta `RBAY_TOKEN` e passa `--probe --url http://127.0.0.1:8791`. Il codice di uscita è `1` se la verifica fallisce e `2` per argomenti non validi.

Per generare i pacchetti in locale da un checkout Git pulito con Python 3.11+, esegui `python3 scripts/package.py`: esporta l’archivio sorgente senza cronologia Git, include il pacchetto Mac se già compilato e crea anche gli archivi Linux se presenti le build cross-compilate in `dist/rbay-agent-linux-{x86_64,aarch64}`. Ricompila tutti i binari dallo stesso commit prima di impacchettare; lo script non carica nulla online.

Il codice del progetto è rilasciato con [licenza MIT](../LICENSE); le dipendenze di terze parti mantengono le rispettive licenze.
