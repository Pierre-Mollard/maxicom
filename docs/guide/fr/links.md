# Liens {#links}

Un lien, c'est ce à quoi maxicom parle : un port série, un appareil en TCP, ou
le replay d'un enregistrement. Ce chapitre explique comment en ouvrir un,
changer ses réglages de ligne, et ce qui se passe quand il disparaît.

Pages liées :

- [Le répertoire](directory.md) : choisir un port ou un lien enregistré, et les
  tester.
- [Liens enregistrés](saved-links.md) : ouvrir un lien par son nom.
- [Liens TCP](tcp-links.md) : un appareil joint par le réseau.
- [Verrous des ports](locks.md) : comment maxicom évite que deux programmes
  utilisent le même port.

## Ouvrir un lien {#opening-a-link}

```text
maxicom [OPTIONS] [LINK | DEVICE]
```

`maxicom --help` liste toutes les options.

### Un port série {#a-serial-port}

```bash
maxicom /dev/ttyUSB0 -b 921600
maxicom COM3
maxicom -D /dev/ttyUSB0 -b 115200
```

Les réglages de ligne ont leurs options : `-b, --baudrate`, `--bits`,
`--parity`, `--stop-bits`, `--flow`, ainsi que `--dtr` et `--rts` pour les
[lignes de contrôle à l'ouverture](#dtr-and-rts-on-open). La valeur d'une option
peut lui être collée : `--baudrate=9600`, `-b9600`.

### Un appareil en TCP {#a-device-over-tcp}

```bash
maxicom tcp://192.168.1.50:4000
maxicom --tcp 192.168.1.50:4000
maxicom telnet://192.168.1.50:2000
maxicom rfc2217://192.168.1.50:3335 -b 9600
```

`tcp://` transporte les octets bruts, `telnet://` parle à un serveur telnet, et
`rfc2217://` à un serveur telnet qui laisse maxicom régler la ligne. Voir [Liens
TCP](tcp-links.md).

### Un lien enregistré {#a-saved-link}

```bash
maxicom board
maxicom board -b 9600    # les options passent avant les réglages enregistrés
```

Le lien s'ouvre avec ses réglages de ligne enregistrés, et les options que vous
donnez les remplacent. Voir [Liens enregistrés](saved-links.md).

maxicom cherche un nom enregistré avant un appareil. Si un chemin est aussi le
nom d'un lien enregistré, utilisez `-D` : il désigne toujours un appareil.

### Un enregistrement {#a-recording}

`maxicom --replay <path>` (ou `file://<path>`) rejoue un enregistrement à la
place d'un appareil. Voir [Replay](capture.md#replay).

### Autres options de démarrage {#other-startup-options}

| Option | Effet |
| --- | --- |
| `-C, --capturefile <path>` | Enregistre le texte reçu dans ce fichier dès le départ |
| `-H, --displayhex` | Ouvre le panneau des octets bruts en hexa |
| `-R, --remotecharset <enc>` | Lit les octets reçus en `utf8`, `ascii`, `cp437` ou `latin1` |
| `--restore`, `--no-restore` | Restaure la dernière session sans demander, ou jamais |
| `--plot <name>` | Montre cette [courbe](plots.md) dans le panneau latéral dès le départ |
| `--config <file>` | Lit les réglages dans ce fichier à la place de `config.toml`, voir [Un autre fichier de réglages](settings.md#another-settings-file) |
| `--write-config` | Met les fichiers de configuration au niveau de cette version et s'arrête, voir [Mettre les fichiers à jour](settings.md#updating-the-files) |
| `--headless` | Tourne sans écran ni clavier, piloté seulement par l'API, voir [Headless](headless.md) |

### Sans appareil donné {#with-no-device-given}

maxicom prend l'appareil dans `[link]` de `config.toml` (voir [Lien par
défaut](#default-link)). S'il est vide aussi, maxicom démarre sur le
[répertoire](directory.md), sans rien d'ouvert, et vous y choisissez un lien.

Si vous fermez le répertoire sans en choisir, un popup « No device » vous
propose d'en choisir un (Enter), de parcourir les sessions passées (`j`) ou de
quitter (Esc). Tant que vous n'avez pas choisi, la barre d'état affiche
`no device`.

### Quand il n'y a rien à choisir {#with-nothing-to-pick}

Sans lien enregistré ni port série, maxicom démarre sur le popup « No device ».
Vous pouvez quand même y lire et rejouer vos sessions passées : `j` ouvre la
[liste des sessions](capture.md#session-browser), sans carte branchée. Quand un
replay s'arrête, le popup revient. Une fois une carte branchée, Enter ouvre le
répertoire, qui liste les ports à chaque ouverture.

## Changer de lien {#switching-links}

Ouvrez le [répertoire](directory.md) avec `Ctrl-a d` et choisissez un autre port
ou lien enregistré, ou utilisez `open` sur la [ligne de
commande](command-line.md) :

```text
open board
open /dev/ttyUSB1
open tcp://192.168.1.50:4000
```

Passer à un autre appareil efface l'écran et ramène la dernière session de cet
appareil. Voir [Restauration](capture.md#restore).

## Réglages de ligne {#line-settings}

`Ctrl-a p` ouvre le popup des réglages de ligne. Un clic sur le baud rate ou le
framing dans la barre d'état l'ouvre aussi. Il règle :

- le baud rate, parmi les valeurs courantes de 9600 à 921600 ;
- les bits de données, la parité et les bits de stop ;
- le contrôle de flux ;
- DTR et RTS à l'ouverture, voir [plus bas](#dtr-and-rts-on-open).

![Le popup des réglages de ligne](../images/line-settings.png)

Enter applique les changements. Pour une vitesse absente de la liste, utilisez
`-b` au démarrage ou la commande `baud`.

Un lien TCP raw ou telnet n'a pas de réglages de ligne, car c'est son pont qui
les fixe : le popup montre seulement son adresse. Un lien RFC 2217 en a, comme
un port série.

### Depuis la ligne de commande {#from-the-command-line}

Les mêmes réglages ont des commandes, pour la [ligne de
commande](command-line.md) ou une touche :

| Commande | Règle |
| --- | --- |
| `baud <rate>` | Le baud rate, de 50 à 4000000, si l'adaptateur l'accepte : `baud 250000` |
| `framing <8N1>` | Les bits de données (5 à 8), la parité (`N`, `E`, `O`) et les bits de stop (1, 2) : `framing 7E1` |
| `flow none\|hw\|sw` | Le contrôle de flux |

Sur un port détaché, ils sont gardés pour sa prochaine ouverture. Un lien TCP
raw ou telnet et un replay les refusent.

### DTR et RTS à l'ouverture {#dtr-and-rts-on-open}

Beaucoup de cartes redémarrent ou lancent leur bootloader à partir des lignes
DTR et RTS. Ce qu'une ouverture leur fait est donc important. Chaque ligne prend
une de ces trois valeurs :

| Valeur | À chaque ouverture |
| --- | --- |
| `keep` (par défaut) | maxicom ne touche pas à la ligne : elle reste comme le système l'a mise |
| `on` | La ligne est activée juste après l'ouverture |
| `off` | La ligne est désactivée juste après l'ouverture |

Réglez-les avec `dtr` et `rts` dans [`[link]`](#default-link) ou dans un [lien
enregistré](saved-links.md), avec `--dtr` et `--rts` au démarrage, ou dans le
popup des réglages de ligne. Ils s'appliquent à chaque ouverture : au démarrage,
quand vous rattachez, à une reconnexion et à un changement de lien. Si vous les
changez pendant que le port est ouvert, ils attendent la prochaine ouverture, et
une notification le dit ; pour bouger une ligne tout de suite, utilisez les
[commandes](command-line.md#control-lines-and-break) `dtr` et `rts`.

Avec `keep`, le résultat dépend du système. Sous Linux et macOS, ouvrir un port
active les deux lignes. Sous Windows, la bibliothèque série de maxicom désactive
les deux.

Quand les deux lignes changent, maxicom les bouge ensemble sous Linux et macOS.
C'est important pour le circuit d'auto-reset habituel des ESP32, qui redémarre
la carte tant que RTS est actif et DTR inactif : bouger les lignes l'une après
l'autre pourrait passer par cet état. Sous Windows, les lignes ne peuvent bouger
qu'une à la fois : RTS est donc désactivé en premier et activé en dernier.

Avec le contrôle de flux matériel (`flow = "rtscts"`), c'est le driver qui
pilote RTS : la valeur `rts` est ignorée. Un port qui refuse ces lignes, comme
un pseudo-terminal, ne s'ouvre pas avec `on` ou `off`.

## Détacher et rattacher {#detach-and-attach}

`Ctrl-a D` détache le lien : maxicom ferme le port mais garde l'écran. Un autre
programme peut alors utiliser le port, un outil de flash ou un autre terminal.
`Ctrl-a D` à nouveau le rouvre.

Si le rattachement échoue, par exemple parce qu'un autre programme a pris le
port entre-temps, le lien reste détaché et son popup reste affiché, avec la
raison : sur un port série, le programme qui l'a quand maxicom peut le savoir.
maxicom ne réessaie pas dans votre dos.

Seules deux choses mettent fin à un détachement : un rattachement qui marche
(`Ctrl-a D`, Entrée dans le popup, `attach`), ou un autre lien qui s'ouvre.
D'ici là, maxicom ne touche pas au port, quoi que fassent vous, un trigger ou un
programme :

- Un `open` qui échoue, ou un choix dans le répertoire, revient au lien détaché.
- Un replay joué entre-temps rend le lien détaché quand il s'arrête. Un `attach`
  pendant le replay y met fin et rattache le lien.
- Un détachement pendant que maxicom se connecte ou se reconnecte arrête aussi
  cela.

Ce que vous tapez pendant qu'un lien se connecte n'est pas envoyé, et maxicom le
dit.

## Quand un port disparaît {#when-a-port-goes-away}

Un port débranché affiche « Connection Lost ». maxicom le rouvre tout seul quand
il revient, et le popup disparaît.

## Liens inactifs {#idle-links}

Un lien qui ne reçoit rien pendant `inactivity_detach_timeout` est détaché, avec
un avertissement. Ainsi, une carte oubliée sur un bureau ne bloque pas son port
pendant des jours. `Ctrl-a D` la rattache.

Le réglage est dans `config.toml`. Il vaut `"4h"` par défaut, et `"0s"` le
désactive.

## Les popups du lien {#the-links-popups}

Quand un lien est détaché, perdu, ou pas encore choisi, un popup le dit :

| Popup | Enter | `d` | Esc |
| --- | --- | --- | --- |
| Detached | Rattache le lien | Ouvre le répertoire | Quitte maxicom |
| Connection Lost | Quitte maxicom | Ouvre le répertoire | Quitte maxicom |
| No device | Ouvre le répertoire | | Quitte maxicom |

Dans le popup « No device », `j` ouvre la [liste des
sessions](capture.md#session-browser).

Vous n'avez pas à répondre à un « Connection Lost » : le lien revient tout seul
en même temps que l'appareil.

Le popup revient chaque fois qu'un popup ouvert par-dessus se ferme : vous ne
perdez donc pas de vue l'état du lien.

## Lien par défaut {#default-link}

La section `[link]` de `config.toml` donne l'appareil et les réglages de ligne
utilisés quand vous ne les donnez pas sur la ligne de commande. Elle est lue au
démarrage, et les options la remplacent.

```toml
[link]
device = ""        # vide : aucun, il faut donner un appareil
baud = 115200
bits = 8
parity = "none"    # none, even, odd
stop_bits = 1
flow = "none"      # none, rtscts, xonxoff
dtr = "keep"       # à l'ouverture : keep, on, off
rts = "keep"
```

- `device` peut aussi être le nom d'un lien enregistré.
- Il n'y a pas d'appareil par défaut : le nom d'un port dépend de l'adaptateur
  (`/dev/ttyUSB0`, `COM3`, `/dev/cu.usbserial-XXXX`).
- Le contrôle de flux est désactivé par défaut, car la plupart des cartes
  USB-UART ne câblent pas les lignes RTS et CTS.
