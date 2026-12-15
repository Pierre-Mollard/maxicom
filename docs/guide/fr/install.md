# Installation {#install}

maxicom est un seul binaire et n'a besoin d'aucune bibliothèque système. Vous
pouvez télécharger un binaire déjà compilé ou le compiler vous-même.

Vous devez le vérifier avant de l'installer au travail ? [Sécurité et
données](security.md) dit à quoi il se connecte, ce qu'il lit et ce qu'il écrit,
et [Vérifier un téléchargement](#check-a-download) comment contrôler une
release.

## Binaires déjà compilés {#prebuilt-binaries}

Chaque release, sur la [page des
releases](https://github.com/Pierre-Mollard/maxicom/releases), contient une
archive par plateforme. Chaque archive contient le binaire, le README, les
licences et les scripts de [complétion du shell](shell-completion.md).

### Quelle archive choisir {#which-archive-to-pick}

Le nom de l'archive dit pour quel processeur et quel système elle est faite.

| Archive | Processeur | Systèmes |
| --- | --- | --- |
| `maxicom-x86_64-unknown-linux-musl.tar.gz` | Intel ou AMD, 64 bits | Toute distribution Linux avec un kernel 3.2 ou plus récent |
| `maxicom-aarch64-unknown-linux-musl.tar.gz` | ARM, 64 bits | Toute distribution Linux avec un kernel 3.2 ou plus récent : Raspberry Pi 3, 4 et 5 avec un OS 64 bits, serveurs ARM, cartes Jetson |
| `maxicom-x86_64-apple-darwin.tar.gz` | Intel | macOS sur les Mac Intel |
| `maxicom-aarch64-apple-darwin.tar.gz` | Apple Silicon (M1 et suivants) | macOS 11 et plus récent |
| `maxicom-x86_64-pc-windows-msvc.zip` | Intel ou AMD, 64 bits | Windows 10 et 11 ; aussi Windows 11 sur ARM, grâce à son émulation x64 |

Sous Linux, `uname -m` affiche le processeur : `x86_64` ou `aarch64`. S'il
affiche `armv7l` ou `armv6l`, le système est en 32 bits (par exemple Raspberry
Pi OS 32 bits). Il n'y a pas de binaire pour lui : [compilez depuis les
sources](#build-from-source).

Les binaires Linux sont compilés avec musl, en lien statique. Ils ne dépendent
pas de la bibliothèque C du système (glibc) : le même binaire tourne sur les
distributions récentes, sur les anciennes comme RHEL 7 et 8, et sur Alpine.

### Versions glibc {#glibc-builds}

Certaines releases ont aussi des binaires Linux liés à glibc, pour tester sur de
vraies cibles. C'est rare : la plupart des releases n'en ont pas. Chacun est
compilé avec une vieille version de glibc, et tourne sur cette version et toutes
les suivantes.

| Archive | glibc | Systèmes |
| --- | --- | --- |
| `maxicom-<processor>-unknown-linux-gnu-glibc2.17.tar.gz` | 2.17 ou plus récent | RHEL et CentOS 7, Debian 8, Ubuntu 14.04, Amazon Linux 2, SLES 12, et tout ce qui est plus récent |
| `maxicom-<processor>-unknown-linux-gnu-glibc2.28.tar.gz` | 2.28 ou plus récent | RHEL, Rocky et Alma 8, Debian 10, Ubuntu 20.04, Fedora 29, et tout ce qui est plus récent |

`<processor>` est `x86_64` ou `aarch64`, comme dans le tableau plus haut.
`ldd --version` affiche la version de glibc du système sur sa première ligne.

Le binaire musl est celui à utiliser. Pour maxicom, la version glibc a une seule
différence utile : elle résout les noms de machines comme le reste du système,
avec `/etc/nsswitch.conf`. Un [lien TCP](tcp-links.md) peut donc utiliser un nom
mDNS en `.local` (avahi), ou une machine connue seulement de LDAP. Le binaire
musl, lui, ne lit que `/etc/hosts` et interroge les serveurs DNS de
`/etc/resolv.conf`.

### Télécharger {#download}

Les noms des archives ne changent pas d'une version à l'autre : ce lien mène
toujours à la dernière release. Sous Linux, par exemple :

```bash
curl -L https://github.com/Pierre-Mollard/maxicom/releases/latest/download/maxicom-x86_64-unknown-linux-musl.tar.gz | tar xz
mkdir -p ~/.local/bin
mv maxicom-x86_64-unknown-linux-musl/maxicom ~/.local/bin/
```

Les binaires ne sont pas signés. Si macOS refuse d'ouvrir maxicom parce que le
développeur ne peut pas être vérifié, retirez la marque de quarantaine posée par
le navigateur : `xattr -d com.apple.quarantine maxicom`. Sous Windows,
SmartScreen peut afficher un avertissement la première fois ; choisissez
**Informations
complémentaires**, puis **Exécuter quand même**.

### Paquets Debian, Ubuntu, Fedora et RHEL {#debian-ubuntu-fedora-and-rhel-packages}

Depuis la 0.1.7, chaque release contient aussi un `.deb` et un `.rpm` du même
binaire statique, pour les deux processeurs :
`maxicom-<processor>-unknown-linux-musl.deb` et `.rpm`. Ils installent `maxicom`
dans `/usr/bin`, les scripts de [complétion du shell](shell-completion.md) là où
bash, zsh et fish les cherchent, ainsi que le README et les licences. Ils ne
dépendent de rien : un seul paquet s'installe sur les systèmes anciens et
récents, à partir de RHEL 7.

```bash
curl -LO https://github.com/Pierre-Mollard/maxicom/releases/latest/download/maxicom-x86_64-unknown-linux-musl.deb
sudo apt install ./maxicom-x86_64-unknown-linux-musl.deb

curl -LO https://github.com/Pierre-Mollard/maxicom/releases/latest/download/maxicom-x86_64-unknown-linux-musl.rpm
sudo dnf install ./maxicom-x86_64-unknown-linux-musl.rpm   # yum sur RHEL 7, zypper sur openSUSE
```

Le `.rpm` est signé avec la clé de release de maxicom. Importez la clé une fois,
après avoir vérifié que son empreinte est
`56D2 1518 A53B C20E F5F9  DB64 584C C193 0BDB FEFF` :

```bash
curl -LO https://github.com/Pierre-Mollard/maxicom/releases/latest/download/maxicom-rpm.asc
gpg --show-keys maxicom-rpm.asc
sudo rpm --import maxicom-rpm.asc
```

`dnf` et `rpm` vérifient ensuite la signature du paquet à l'installation, et
`rpm -K maxicom-x86_64-unknown-linux-musl.rpm` la vérifie à part. Sans la clé,
`dnf` installe quand même le paquet avec un avertissement, et un simple `rpm -i`
le refuse sur les Fedora récentes, qui exigent une signature.

Ces paquets ne viennent d'aucun dépôt, donc le système ne les met pas à jour :
installez ceux de la release suivante de la même façon.
`sudo apt remove maxicom` ou `sudo dnf remove maxicom` le désinstalle. Il vous
reste à rejoindre le groupe du port série, voir [Permissions](#permissions).

### Vérifier un téléchargement {#check-a-download}

`SHA256SUMS`, à côté des archives, dit si un téléchargement est arrivé entier.
Dans le dossier de l'archive :

```bash
curl -LO https://github.com/Pierre-Mollard/maxicom/releases/latest/download/SHA256SUMS
sha256sum --check --ignore-missing SHA256SUMS
```

Depuis la 0.1.7, chaque fichier d'une release a aussi une attestation : GitHub
signe qu'il a été compilé par le workflow de release de maxicom, depuis ce
dépôt, au tag de la release. La [CLI de GitHub](https://cli.github.com) la
vérifie, et peut exiger le tag :

```bash
gh attestation verify maxicom-x86_64-unknown-linux-musl.tar.gz \
  --repo Pierre-Mollard/maxicom --source-ref refs/tags/v0.1.8
```

La vérification échoue si le fichier a changé après la compilation, ou s'il a
été compilé ailleurs.

`maxicom-sbom.cdx.json` est le SBOM de la release, la liste de ses composants,
au format CycloneDX : chaque crate compilée dans maxicom, pour toutes les
plateformes, avec sa version et sa licence, telles que `Cargo.lock` les fixe. Il
a aussi son attestation, pour chaque archive :

```bash
gh attestation verify maxicom-x86_64-unknown-linux-musl.tar.gz \
  --repo Pierre-Mollard/maxicom --predicate-type https://cyclonedx.org/bom
```

## Compiler depuis les sources {#build-from-source}

maxicom se compile avec Rust 1.85 ou plus récent (édition 2024), que vous pouvez
installer avec [rustup](https://rustup.rs).

```bash
cargo install maxicom                                              # depuis crates.io
cargo install --git https://github.com/Pierre-Mollard/maxicom      # le code le plus récent
```

Depuis un clone, lancez `cargo build --release`. Le binaire est alors
`target/release/maxicom`.

## Vérifier que tout marche {#check-it-works}

Lancez `maxicom --version`. `maxicom --help` liste les options.

Pour compléter les options et vos liens enregistrés avec Tab, installez la
[complétion du shell](shell-completion.md).

## Linux {#linux}

### Noms des ports {#port-names}

| Nom | Utilisé pour |
| --- | --- |
| `/dev/ttyUSB0` | Les adaptateurs USB-UART : CP210x, CH340, FTDI |
| `/dev/ttyACM0` | Les cartes avec USB natif : Arduino, STM32, ESP32-S3 |
| `/dev/ttyS0` | Les UART de la carte mère |

### Permissions {#permissions}

Les ports série appartiennent à un groupe : `dialout` sur Debian, Ubuntu et
Fedora, `uucp` sur Arch. Rejoignez-le une fois, puis fermez et rouvrez votre
session :

```bash
sudo usermod -aG dialout "$USER"
```

Tant que ce n'est pas fait, le port refuse de s'ouvrir avec une erreur de
permission. Le test du [répertoire](directory.md) le signale aussi, avec le nom
du groupe qui possède le port : `no access: join dialout`.

## macOS {#macos}

Les ports s'appellent `/dev/cu.usbserial-XXXX`, `/dev/cu.usbmodemXXXX` ou
`/dev/cu.SLAB_USBtoUART`.

Utilisez les noms en `cu.`. Un nom en `tty.` attend la ligne de porteuse
(carrier), que la plupart des cartes ne pilotent pas : il ne s'ouvre donc
jamais.

Pas besoin de taper le nom : le répertoire (`Ctrl-a d`) liste les ports.

## Windows {#windows}

Les ports s'appellent `COM3`, `COM4`... Le chemin de périphérique marche aussi :
`maxicom \\.\COM10`.

Lancez maxicom dans Windows Terminal, le terminal par défaut de Windows 11.
L'ancienne fenêtre de console n'est pas testée.

Il n'y a pas de groupe à rejoindre, mais un seul programme à la fois peut ouvrir
un port. Fermez d'abord le moniteur série de l'IDE Arduino ou PuTTY.

### L'installeur {#the-installer}

Depuis la 0.1.7, chaque release contient aussi
`maxicom-x86_64-pc-windows-msvc.msi`. Il installe maxicom dans
`C:\Program Files\maxicom\bin`, avec le README et les licences un dossier
au-dessus, et ajoute ce dossier au `PATH` du système : ouvrez un nouveau
terminal et `maxicom` se lance de partout. Il demande les droits
d'administrateur. Un `.msi` plus récent remplace la version installée ;
**Applications
installées**, dans les Paramètres (ou
`msiexec /x maxicom-x86_64-pc-windows-msvc.msi`), la désinstalle.

L'installeur demande où installer maxicom et vous laisse refuser le changement
du `PATH`. Pour une installation silencieuse, comme avec un outil de
déploiement :

```powershell
msiexec /i maxicom-x86_64-pc-windows-msvc.msi /qn
```

Comme le `.zip`, l'installeur n'est pas signé : SmartScreen peut afficher un
avertissement avant de le lancer.

## WSL2 {#wsl2}

WSL2 ne voit pas tout seul les ports USB du PC. Vous avez trois solutions :

- **Transférer l'adaptateur** avec
  [usbipd-win](https://github.com/dorssel/usbipd-win) : lancez
  `usbipd attach --wsl --busid <id>` dans Windows, et le port apparaît comme
  `/dev/ttyUSB0` dans WSL.
- **Utiliser la version Windows** de maxicom.
- **Joindre la carte en TCP**, avec un pont TCP-UART dans son firmware ou
  ser2net sur une autre machine. Voir [Liens TCP](tcp-links.md).

## Où sont ses fichiers {#where-its-files-are}

| | Linux | macOS | Windows |
| --- | --- | --- | --- |
| Configuration | `~/.config/maxicom/` | `~/Library/Application Support/maxicom/` | `%APPDATA%\maxicom\` |
| Sauvegardes de session | `~/.cache/maxicom/sessions/` | `~/Library/Caches/maxicom/sessions/` | `%LOCALAPPDATA%\maxicom\sessions\` |

Sous Linux, `XDG_CONFIG_HOME` et `XDG_CACHE_HOME` les déplacent.

- `maxicom --cache-dir` affiche le dossier des sauvegardes, pratique pour
  `cd "$(maxicom --cache-dir)"`.
- Le popup des réglages montre le dossier de configuration, et `C` copie son
  chemin.

Les fichiers de configuration sont écrits avec leurs valeurs par défaut au
premier démarrage. Voir [Réglages](settings.md).
