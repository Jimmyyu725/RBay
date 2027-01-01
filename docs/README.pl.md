<p align="center">
  <img src="../assets/mark.svg" width="104" alt="RBay">
</p>

# RBay

[English](README.en.md) · [简体中文](../README.md) · [繁體中文](README.zh-Hant.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Français](README.fr.md) · [Italiano](README.it.md) · [Nederlands](README.nl.md) · **Polski** · [Português (Brasil)](README.pt-BR.md) · [Русский](README.ru.md)

RBay to narzędzie do monitorowania serwerów NAS i zarządzania nimi napisane w języku Rust. Natywny klient macOS korzysta z GPUI i wyświetla w czasie rzeczywistym obciążenie procesora, zużycie pamięci, aktywność dysków, ruch sieciowy i stan kontenerów Docker. Agent działa w systemach Linux i macOS, domyślnie w trybie tylko do odczytu. Demo offline nie wymaga konta w chmurze ani instalowania agenta.

## Trzy sposoby uruchomienia

### 1. Demo offline i kompilacja na Macu

Jeśli masz już pakiet aplikacji, kliknij dwukrotnie **RBay.app**. Aby zbudować projekt ze źródeł na Macu z Xcode i Rust stable:

```sh
./scripts/build.sh
open dist/RBay.app
```

Domyślnie wyświetlany jest wirtualny host **Atlas**. Metryki są symulowane lokalnie — demo nie łączy się ze zdalnymi hostami ani nie montuje udziałów. Po ponownym uruchomieniu aplikacja znów startuje w trybie demo. Binaria budowane są pod lokalną architekturę, podpisywane lokalnie (ad-hoc) i nie są notoryzowane przez Apple.

### 2. Podgląd rzeczywistych danych na Macu

Uruchom w katalogu głównym repozytorium:

```sh
./scripts/try-local.sh
```

Skrypt zbuduje brakujące binaria klienta i agenta, wygeneruje jednorazowy token, uruchomi lokalnego agenta i nawiąże połączenie. Po zamknięciu okna tymczasowy agent kończy działanie; żadna usługa systemowa nie jest instalowana. W razie konfliktu portów użyj `RBAY_PORT=18791 ./scripts/try-local.sh`.

### 3. Podłączenie własnego NAS z systemem Linux

1. Upewnij się, że host uruchamia samodzielne binaria Linux i ma dostęp SSH. Zwykłe udziały SMB lub panel WWW producenta nie dostarczają metryk monitorowania. Użyj `rbay-agent` dla właściwej architektury albo zbuduj ze źródeł:
   ```sh
   cargo build --release --locked --manifest-path agent/Cargo.toml
   ```
2. Przygotuj losowy token (np. 48 znaków alfanumerycznych z menedżera haseł; dozwolone jest od 24 do 1024 znaków ASCII bez białych znaków). Wczytaj go w Bash bez wyświetlania i uruchom agenta:
   ```bash
   read -rsp 'RBay token: ' RBAY_TOKEN; echo
   export RBAY_TOKEN
   ./agent/target/release/rbay-agent
   ```
   W przypadku gotowego pakietu Linux przejdź do rozpakowanego katalogu i zastąp ostatnią linię przez `./rbay-agent`. Agent nasłuchuje wyłącznie na `127.0.0.1` (domyślny port `8791`).
3. Na Macu otwórz nowe okno terminala, wpisz własny login i adres SSH oraz pozostaw sesję uruchomioną:
   ```sh
   ssh -N -o ExitOnForwardFailure=yes -L 127.0.0.1:8791:127.0.0.1:8791 user@nas.example.org
   ```
4. Otwórz RBay, kliknij **Połącz urządzenie → Dodaj urządzenie**, pozostaw tryb `RBay Agent` oraz `http://127.0.0.1:8791`, wpisz token i wybierz **Zweryfikuj i połącz**. Dla kolejnego hosta użyj innego lokalnego portu albo własnego reverse proxy HTTPS.

## Widoki i skróty klawiszowe

| Skrót | Widok | Funkcja |
| --- | --- | --- |
| ⌘1 | Przegląd | CPU, pamięć, temperatury i I/O dysku. Kliknięcie karty pokazuje obciążenie rdzeni oraz historię 5 min, 15 min i 1 godz. |
| ⌘2 | Pamięć masowa | Zajęte miejsce woluminu systemowego i punktów montowania; tryb Zgodny portal obsługuje też pule pamięci i zbiory danych |
| ⌘3 | Sieć | Prędkość i sumy godzinowe, dzienne oraz miesięczne. Agent liczy czas w UTC bez podziału na Internet i LAN |
| ⌘4 | Kontenery Docker | Filtrowanie wg stanu i podgląd obrazu. Wymaga jawnego `RBAY_DOCKER=1` na hoście; aplikacja nie eskaluje uprawnień |
| ⌘5 | Udziały | Przekazuje dodane adresy SMB do Finder bez przejmowania logowania ani operacji na plikach |
| ⌘6 | Usługi | Otwiera w przeglądarce własne skróty HTTPS oraz usługi HTTPS z tego samego źródła |
| ⌘7 | Urządzenia | Dodawanie, przełączanie, edycja, usuwanie, ponowne łączenie hostów i powrót do trybu demo |

Dodatkowe skróty: `⌘R` ręczne odświeżenie, `⇧⌘P` wstrzymanie/wznowienie auto-odświeżania, `⌘W` zamknięcie okna / zakończenie. Brakujące czujniki wyświetlają `—`. Historia i ruch są przechowywane wyłącznie w pamięci agenta i zerują się po restarcie. Prędkość na żywo odświeża się co ok. 2 sekundy, a pojemność dysków może mieć do minuty opóźnienia. Nie sumuj woluminów, które mogą współdzielić fizyczny dysk.

**Konsola WWW, pliki i przestrzeń dyskowa:** Uruchom agenta z ustawieniem `RBAY_WEB=1`, otwórz `http://127.0.0.1:8791/console/` lokalnie lub przez tunel SSH i podaj ten sam token. Dostęp do plików jest domyślnie wyłączony. Ustaw `RBAY_FILES_ROOT` na bezwzględną ścieżkę istniejącego, wydzielonego katalogu, aby przeglądać i pobierać pliki. Po ustawieniu `RBAY_FILES_WRITE=1` każdy posiadacz tokenu administratora może też przesyłać pliki, tworzyć foldery, zmieniać nazwy, przenosić elementy do kosza i je przywracać oraz ustawiać próg ostrzeżenia i rezerwę wolnego miejsca. Uprawnienia do Dockera są niezależne.

**Opcjonalne zarządzanie kontenerami:** Sprawdź kontekst Dockera i `DOCKER_HOST`, a następnie uruchom agenta z ustawieniami `RBAY_DOCKER=1` i `RBAY_MANAGE=containers`. Każda osoba mająca token administratora może wtedy uruchamiać, zatrzymywać i ponownie uruchamiać wszystkie kontenery z dostępnymi opcjami zarządzania na liście. Rozwiń wiersz, aby zobaczyć działania. Klient wymaga potwierdzenia zatrzymania i ponownego uruchomienia. Agent blokuje zatrzymywanie i ponowne uruchamianie kontenerów z opcją `--rm`, ponieważ Docker by je usunął. Usuń `RBAY_MANAGE` i uruchom agenta ponownie, aby przywrócić tryb tylko do odczytu. Demo i portal zawsze działają tylko do odczytu.

## Wiele pul i RBay OS

Po włączeniu `RBAY_WEB=1` użyj `RBAY_SITE` zamiast `RBAY_FILES_ROOT`, aby wskazać prywatny katalog z plikiem `pools.json`. Każda pula korzysta z istniejącego katalogu lub punktu montowania. Na Macu otwórz **Członkowie** lub **Udziały sieciowe** w widoku udostępnionych plików. Członkowie logują się do konsoli własnym tokenem i mają tylko uprawnienia do plików nadane dla danej puli. Reguły SMB/NFS generują projekty konfiguracji, które należy sprawdzić i ręcznie zastosować na serwerze.

Uruchom `RBay Console.command` na Macu, aby wypróbować `Team` (odczyt i zapis) i `Archive` (tylko odczyt). Tworzenie rozruchowych obrazów dysku wirtualnego opartych na systemie Debian 13 dla ARM64 i amd64 opisano w `os/IMAGE.md`. Instalację, aktualizację, powrót do poprzedniej wersji i odzyskiwanie opisano w `os/INSTALL.md`.

Na fizycznym komputerze użyj obrazu instalacyjnego ISO dla AMD64 (BIOS/UEFI) lub ARM64 (UEFI). Najpierw wykonaj kopię zapasową i ręcznie potwierdź wybór dysku. [ISO · 简体中文](../os/iso/README.md)

## Język interfejsu

Język interfejsu można przełączyć w dowolnej chwili w pasku bocznym (**Język**) lub w menu **Language**. Dostępna jest opcja **Zgodny z systemem** oraz 13 wariantów regionalnych; zmiana działa od razu i zapisuje się lokalnie na tym Macu. Dla pojedynczego uruchomienia język można wskazać parametrem:

```sh
dist/RBay.app/Contents/MacOS/RBay --lang pl
```

## Prywatność, dane i połączenia

- Mac zapisuje wyłącznie nazwę urządzenia, adres, tryb połączenia, ścieżki SMB oraz linki usług w pliku `~/Library/Application Support/RBay/servers.json`. Nie umieszczaj tam haseł ani tokenów. Token dostępu jest przechowywany tylko w pamięci bieżącej sesji i wymaga ponownego wpisania po restarcie. Usunięcie urządzenia dotyczy wyłącznie konfiguracji na Macu.
- Poza lokalnym adresem loopback akceptowany jest wyłącznie protokół HTTPS, a klient nie podąża za przekierowaniami. Przykłady: `smb://nas.local/Shared`, `https://photos.example.org` (wiele wpisów oddziel przecinkami; bez danych logowania, parametrów zapytania i fragmentów).
- Tryb **Zgodny portal** jest przeznaczony dla usług HTTPS tylko do odczytu implementujących ten sam protokół JSON, z kontrolą dostępu po stronie sieci lub reverse proxy. Nie wysyła tokenu; rozdziela ruch Internet/LAN i korzysta z etykiet czasu portalu. Specyfikację pól i punktów końcowych opisują [dokumentacja agenta](../agent/README.md) i [model danych](../src/model.rs).
- Przy przekroczeniu czasu sprawdź tunel SSH. Przy nieaktualnych próbkach sprawdź agenta i zegary systemowe obu maszyn. Nie używaj symulowanych danych demo do diagnozy rzeczywistego sprzętu.

## Rozwój, weryfikacja i lokalne pakowanie

Klient Mac i agent mają niezależnie zablokowane zależności. Na Linuksie wystarczy kompilować i testować katalog `agent/` bez bibliotek graficznych. Na Macu uruchom z katalogu głównego:

```sh
./scripts/check.sh
./scripts/build.sh
./scripts/build-agent.sh
dist/RBay.app/Contents/MacOS/RBay --probe
./scripts/try-local.sh --probe
```

Pierwsze wywołanie `--probe` sprawdza demo offline, drugie uruchamia lokalnego agenta. Aby przetestować działającego agenta, ustaw zmienną `RBAY_TOKEN` i przekaż `--probe --url http://127.0.0.1:8791`. Kod wyjścia `1` oznacza błąd sondy, a `2` błąd argumentów.

Do lokalnego tworzenia paczek w czystym repozytorium Git (Python 3.11+) służy `python3 scripts/package.py`. Skrypt eksportuje archiwum źródłowe bez historii Git, paczkę dla Maca (jeśli zbudowana) oraz paczki dla Linuksa przy obecności `dist/rbay-agent-linux-{x86_64,aarch64}`. Przed pakowaniem przebuduj wszystkie binaria z tego samego commitu. Skrypt niczego nie wysyła.

Kod tego projektu udostępniany jest na [licencji MIT](../LICENSE); zależności zewnętrzne zachowują własne licencje.
