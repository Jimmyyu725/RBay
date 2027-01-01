<p align="center">
  <img src="../assets/mark.svg" width="104" alt="RBay">
</p>

# RBay

[English](README.en.md) · [简体中文](../README.md) · [繁體中文](README.zh-Hant.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [Deutsch](README.de.md) · [Español](README.es.md) · **Français** · [Italiano](README.it.md) · [Nederlands](README.nl.md) · [Polski](README.pl.md) · [Português (Brasil)](README.pt-BR.md) · [Русский](README.ru.md)

RBay est un outil de supervision et de gestion de NAS écrit en Rust. Son client natif pour macOS utilise GPUI pour afficher en temps réel l’utilisation du processeur et de la mémoire, l’activité des disques, le trafic réseau et l’état des conteneurs Docker. L’agent fonctionne sous Linux et macOS, en lecture seule par défaut. La démo hors ligne ne nécessite ni compte cloud ni agent.

## Trois façons de démarrer

### 1. Explorer l’interface (démo hors ligne)

Si vous disposez déjà du paquet d’application, double-cliquez sur **RBay.app**. Pour compiler depuis les sources sur un Mac doté de Xcode et de Rust stable :

```sh
./scripts/build.sh
open dist/RBay.app
```

Par défaut, l’application affiche l’hôte virtuel **Atlas**. Les mesures sont simulées localement : la démo n’interroge aucun hôte distant et ne monte aucun partage, et l’application redémarre en mode démo à la réouverture. La compilation cible l’architecture locale avec une signature ad hoc, sans notarisation Apple.

### 2. Afficher des données réelles sur votre Mac

Depuis la racine du projet :

```sh
./scripts/try-local.sh
```

Le script compile le client et l’agent si les binaires manquent, génère un jeton à usage unique, démarre l’agent local et connecte RBay. L’agent temporaire s’arrête à la fermeture de la fenêtre et aucun service système n’est installé. En cas de conflit de port, lancez `RBAY_PORT=18791 ./scripts/try-local.sh`.

### 3. Connecter votre propre NAS (Linux)

1. Vérifiez que l’hôte peut exécuter un binaire Linux autonome et dispose d’un accès SSH. Un simple partage SMB ou l’interface web du fabricant ne fournit pas directement de métriques. Utilisez le binaire `rbay-agent` adapté à votre architecture ou compilez-le depuis la racine des sources :
   ```sh
   cargo build --release --locked --manifest-path agent/Cargo.toml
   ```
2. Préparez un jeton aléatoire (par exemple 48 caractères alphanumériques issus d’un gestionnaire de mots de passe), saisissez-le sans écho dans Bash et démarrez l’agent :
   ```bash
   read -rsp 'RBay token: ' RBAY_TOKEN; echo
   export RBAY_TOKEN
   ./agent/target/release/rbay-agent
   ```
   Avec une archive Linux précompilée, placez-vous dans le dossier extrait et remplacez la dernière ligne par `./rbay-agent`. Par défaut, l’agent écoute uniquement sur `127.0.0.1:8791`.
3. Dans un nouveau terminal sur le Mac, ouvrez une redirection de port locale SSH (adaptez l’utilisateur et l’adresse) et laissez la session active :
   ```sh
   ssh -N -o ExitOnForwardFailure=yes -L 127.0.0.1:8791:127.0.0.1:8791 user@nas.example.org
   ```
4. Ouvrez RBay, cliquez sur **Connecter un appareil → Ajouter un appareil**, conservez le mode `RBay Agent` et l’adresse `http://127.0.0.1:8791`, saisissez le jeton puis cliquez sur **Vérifier et connecter**. Pour un second hôte, choisissez un autre port local. Vous pouvez aussi pointer vers votre propre proxy inverse HTTPS.

## Langue de l’interface

Vous pouvez changer la langue à tout moment depuis **Langue** dans la barre latérale ou via le menu **Language**. RBay propose **Suivre le système** ainsi que 13 options régionales ; le changement s’applique immédiatement et est conservé sur ce Mac. Pour forcer une langue sur un lancement unique, utilisez `--lang`, par exemple :

```sh
dist/RBay.app/Contents/MacOS/RBay --lang fr
```

## Vues et raccourcis clavier

| Raccourci | Vue | Contenu |
| --- | --- | --- |
| ⌘1 | Vue d’ensemble | CPU, mémoire, température et E/S disque. Cliquez sur une carte pour la charge par cœur et l’historique 5 min, 15 min et 1 h |
| ⌘2 | Stockage | Espace utilisé sur le volume système et les volumes montés ; le mode Portail compatible peut aussi exposer pools et datasets |
| ⌘3 | Réseau | Débits en direct et totaux par heure, jour et mois. L’agent comptabilise en UTC sans distinguer trafic local et externe |
| ⌘4 | Conteneurs Docker | Filtrage par état et affichage de l’image en détail. Nécessite `RBAY_DOCKER=1` sur l’hôte ; aucune élévation de privilèges automatique |
| ⌘5 | Partages | Ouvre les chemins SMB ajoutés directement dans le Finder, sans prendre en charge l’authentification ni les opérations de fichiers |
| ⌘6 | Services | Ouvre dans le navigateur vos liens HTTPS personnalisés et ceux du catalogue HTTPS de même origine |
| ⌘7 | Appareils et connexion | Ajouter, changer, modifier, supprimer ou reconnecter un hôte, ou revenir à la démo à tout moment |

Raccourcis supplémentaires : **⌘R** actualise manuellement, **⇧⌘P** met en pause ou reprend l’actualisation auto et **⌘W** ferme l’application. Les capteurs absents affichent `—`. L’historique et le trafic résident dans la mémoire de l’agent et repartent à zéro après redémarrage. Les débits en direct se rafraîchissent toutes les ~2 s et la capacité peut avoir jusqu’à une minute de décalage. Des volumes distincts pouvant partager le même disque, n’additionnez pas leurs valeurs directement.

**Console web, fichiers et stockage :** Lancez l’agent avec `RBAY_WEB=1`, ouvrez `http://127.0.0.1:8791/console/` en local ou via le tunnel SSH et saisissez le même jeton. L’accès aux fichiers est désactivé par défaut. Indiquez dans `RBAY_FILES_ROOT` le chemin absolu d’un dossier dédié existant pour consulter et télécharger les fichiers en lecture seule. Avec `RBAY_FILES_WRITE=1`, toute personne ayant le jeton d’administration peut aussi envoyer des fichiers, créer des dossiers, renommer des éléments, les mettre à la corbeille, les restaurer et régler le seuil d’alerte et la réserve d’espace libre. Les droits Docker sont indépendants.

**Gestion facultative des conteneurs :** Vérifiez le contexte Docker et `DOCKER_HOST`, puis lancez l’agent avec `RBAY_DOCKER=1` et `RBAY_MANAGE=containers`. Toute personne détenant le jeton d’administration peut alors démarrer, arrêter ou redémarrer chaque conteneur gérable de la liste. Dépliez la ligne pour accéder aux actions. Le client demande confirmation avant tout arrêt ou redémarrage. L’agent refuse d’arrêter ou de redémarrer les conteneurs lancés avec `--rm`, car Docker les supprimerait. Retirez `RBAY_MANAGE` et relancez l’agent pour revenir en lecture seule. La démo et le portail restent en lecture seule.

## Plusieurs pools et RBay OS

Avec `RBAY_WEB=1`, utilisez `RBAY_SITE` à la place de `RBAY_FILES_ROOT` pour indiquer le dossier privé contenant `pools.json`. Chaque pool repose sur un dossier existant ou un point de montage. Sur Mac, ouvrez **Membres** ou **Partages réseau** depuis la vue des fichiers partagés. Les membres se connectent à la console web avec un jeton personnel et n’accèdent qu’aux fichiers autorisés dans chaque pool. Les règles SMB/NFS génèrent des projets de configuration à vérifier et à appliquer manuellement sur le serveur.

Sur Mac, lancez `RBay Console.command` pour essayer `Team` (lecture et écriture) et `Archive` (lecture seule). Consultez `os/IMAGE.md` pour créer des images de disque virtuel amorçables basées sur Debian 13 pour ARM64 et amd64. L’installation, la mise à niveau, le retour à la version précédente et la restauration sont décrits dans `os/INSTALL.md`.

Pour une installation sur machine physique, choisissez l’ISO AMD64 (BIOS/UEFI) ou ARM64 (UEFI). Sauvegardez vos données puis confirmez le disque cible manuellement. [ISO · 简体中文](../os/iso/README.md)

## Confidentialité, données et sécurité

- Le Mac enregistre uniquement le nom d’appareil, l’adresse, le mode de connexion, les chemins SMB et les liens de services dans `~/Library/Application Support/RBay/servers.json`. N’y placez aucun secret. Le jeton d’accès reste uniquement en mémoire pour la session en cours et doit être ressaisi après redémarrage. Supprimer un appareil n’affecte que la configuration sur le Mac.
- Hors adresses de bouclage locales, seul HTTPS est accepté et le client ne suit pas les redirections. Exemples : `smb://nas.local/Shared` et `https://photos.example.org` (plusieurs entrées séparées par des virgules, sans identifiants, paramètres de requête ni fragment).
- Le mode **Portail compatible** s’adresse uniquement aux services HTTPS implémentant le même protocole JSON avec contrôle d’accès par réseau ou proxy inverse ; aucun jeton n’est envoyé, le trafic Internet et LAN est distingué et l’horodatage suit les libellés du portail. Voir la [documentation de l’agent](../agent/README.md) et le [modèle de données](../src/model.rs).
- En cas de délai dépassé, vérifiez le tunnel SSH ou le réseau. Si un échantillon apparaît expiré, vérifiez l’agent et l’horloge système des deux machines. En mode démo, ajoutez ou sélectionnez un appareil avant d’interpréter les mesures.

## Développement, vérification et empaquetage local

Le client Mac et l’agent verrouillent séparément leurs dépendances. Sous Linux, il suffit de compiler et tester dans `agent/`, sans bibliothèques graphiques. Sur Mac, depuis la racine du dépôt :

```sh
./scripts/check.sh
./scripts/build.sh
./scripts/build-agent.sh
dist/RBay.app/Contents/MacOS/RBay --probe
./scripts/try-local.sh --probe
```

Le premier `--probe` vérifie la démo hors ligne ; le second lance un véritable agent local. Pour sonder un agent déjà en cours d’exécution, exportez `RBAY_TOKEN` puis passez `--probe --url http://127.0.0.1:8791`. Le code de retour vaut `1` en cas d’échec de sonde et `2` en cas d’argument invalide.

Pour créer les archives localement depuis un dépôt Git propre avec Python 3.11+, exécutez `python3 scripts/package.py` : le script exporte une archive source sans historique Git, inclut l’archive Mac si les binaires sont compilés et empaquette aussi les versions Linux si `dist/rbay-agent-linux-{x86_64,aarch64}` est présent. Recompilez tous les binaires depuis le même commit au préalable ; rien n’est téléversé.

Le code du projet est distribué sous [licence MIT](../LICENSE) ; les dépendances tierces conservent leurs propres licences.
