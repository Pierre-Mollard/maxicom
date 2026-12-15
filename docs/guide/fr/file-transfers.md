# Transferts de fichiers {#file-transfers}

maxicom transfère des fichiers de trois façons :

| Commande | Transfère | Pour |
| --- | --- | --- |
| `send-file <path> [line-delay-ms]` | Un fichier vers l'appareil, ses octets tels quels, au rythme du baud rate | Un script collé dans un shell, un fichier texte vers une console |
| `upload <protocol> <path>` | Un fichier vers l'appareil, en paquets XMODEM ou YMODEM, chacun vérifié et renvoyé s'il est abîmé | Un bootloader ou un programme qui attend un fichier : `loady` et `loadx` de U-Boot, `rx`, `rb`, beaucoup de bootloaders de microcontrôleurs |
| `download <protocol> [path]` | Des fichiers depuis l'appareil, en paquets XMODEM ou YMODEM | `sb` ou `sx` sur une carte Linux, un bootloader qui envoie sa mémoire ou ses logs |

Elles se lancent depuis la [ligne de commande](command-line.md) (`Ctrl-a :`). Le
chemin se complète avec les fichiers du disque, `~` est votre dossier personnel,
et un chemin avec des espaces se met entre guillemets. Un seul transfert tourne
à la fois.

Le travail sur le disque se fait dans un thread à part : un disque lent ou
bloqué (un lecteur réseau) ne fige donc jamais l'écran. Un fichier à envoyer est
ouvert tout de suite, donc un mauvais chemin est signalé aussitôt, puis lu en
entier en mémoire avant que ses octets partent : le transfert attend pendant ce
temps, comme il attend le récepteur. Les fichiers d'un download sont écrits au
fur et à mesure, et le download se termine une fois qu'ils sont tous sur le
disque.

## Envoyer un fichier tel quel {#sending-a-file-as-it-is}

`send-file` envoie les octets du fichier sans emballage, au rythme du baud rate
et du framing (10 bits par octet en 8N1, 12 en 8E2). L'écran reste en direct, et
le fichier peut avoir n'importe quelle taille.

Avec un délai, il attend ce temps-là après chaque ligne, pour un appareil sans
contrôle de flux qui traite une ligne à la fois :

```text
send-file ~/scripts/setup.sh 50
```

Le lien reste à vous pendant ce temps : ce que vous tapez part entre ses
morceaux. Une ligne de commande attend que le fichier soit passé :
`send-file a; send b` envoie `b` une fois `a` envoyé, et les lignes que vous
lancez entre-temps attendent derrière. `cancel` n'attend pas : il arrête le
fichier et abandonne ce qui l'attendait.

## Envoyer avec XMODEM ou YMODEM {#uploading-with-xmodem-or-ymodem}

`upload` envoie le fichier avec un protocole piloté par le côté qui reçoit. Le
récepteur demande le fichier, vérifie chaque paquet, et redemande ceux qui sont
abîmés. Les protocoles sont intégrés à maxicom : il ne lance aucun autre
programme.

```text
upload ymodem ~/build/u-boot.itb
```

### Quel protocole {#which-protocol}

| Protocole | Paquets | Le récepteur reçoit | Récepteurs |
| --- | --- | --- | --- |
| `ymodem` | 1024 octets | Le nom du fichier, sa taille exacte et sa date | `loady` de U-Boot, `rb`, la plupart des bootloaders YMODEM |
| `xmodem-1k` | 1024 octets | Les données, avec un dernier paquet complété | `loadx` de U-Boot, `rx` |
| `xmodem` | 128 octets | Les données, avec un dernier paquet complété | Les bootloaders anciens ou petits qui ne connaissent que XMODEM |

XMODEM n'envoie pas la taille : le fichier reçu se termine donc par jusqu'à 1023
octets de remplissage (`0x1A`). Cela ne gêne pas la plupart des bootloaders :
l'image donne sa propre taille. Choisissez YMODEM quand le récepteur le connaît.

C'est aussi le récepteur qui choisit comment les paquets sont vérifiés : un
simple checksum ou un CRC. Les paquets de 1024 octets demandent le CRC :
`xmodem-1k` et `ymodem` reviennent donc à des paquets de 128 octets quand le
récepteur demande le checksum.

### Un exemple avec U-Boot {#an-example-with-u-boot}

Au prompt de U-Boot, lancez le récepteur, puis l'upload :

```text
=> loady ${loadaddr}
## Ready for binary (ymodem) download to 0x40200000 at 115200 bps...
C
```

```text
upload ymodem ~/build/kernel.itb
```

À la fin, U-Boot affiche la taille reçue :

```text
## Total Size      = 0x0054a1c0 = 5546432 Bytes
## Start Addr      = 0x40200000
```

`crc32 ${loadaddr} ${filesize}` affiche ensuite le CRC-32 de ce qui est arrivé.
Sous Linux, `crc32 kernel.itb` (du paquet `libarchive-zip-perl`) affiche celui
du fichier, ou avec Python :

```sh
python3 -c "import zlib,sys;print(hex(zlib.crc32(open(sys.argv[1],'rb').read())))" kernel.itb
```

Pour XMODEM, utilisez `loadx ${loadaddr}` et `upload xmodem-1k`.

### Démarrer le récepteur {#starting-the-receiver}

L'ordre n'a pas d'importance : lancez le récepteur puis `upload`, ou d'abord
`upload` puis le récepteur. Tant que le récepteur n'a rien demandé, la ligne de
progression affiche `waiting for the receiver (C or NAK)` et le lien marche
comme d'habitude : vous pouvez donc encore taper `loady`.

Un récepteur redemande toutes les quelques secondes : U-Boot environ chaque
seconde, `rx` et `rb` toutes les dix. Un `upload` tapé après sa première demande
démarre à la suivante. Le premier `C` envoyé s'affiche à l'écran, car l'upload
n'existait pas encore.

Sans réponse pendant 60 secondes, l'upload s'arrête avec
`no NAK or C from the receiver: is it waiting (loady, loadx, rx)?`.

### Pendant l'envoi {#while-it-runs}

Une fois que le récepteur a demandé le fichier, le lien appartient à l'upload
jusqu'à la fin : un octet en trop casserait un paquet, et certains octets
arrêtent même le récepteur.

- Ce que vous tapez n'est pas envoyé. Une notification le dit une fois :
  `A file transfer is running: cancel stops it`. Une ligne tapée en mode ligne
  reste dans sa zone de saisie, pour l'envoyer ensuite.
- `send`, `send-hex`, `send-line` et `mash` sont refusés.
- Les réponses du récepteur ne sont pas affichées, et maxicom ne répond pas aux
  requêtes de terminal de l'appareil.
- Tout le reste marche : défilement, mode copie, recherche, popups.

Ce que l'appareil affiche avant le début du récepteur, et après la fin de
l'upload, comme la ligne `## Total Size` de U-Boot, s'affiche normalement.

La [sauvegarde de session](capture.md#session-backup) et un [enregistrement
complet](capture.md#full-recordings) gardent tous les octets reçus, réponses du
récepteur comprises. Un [enregistrement texte](capture.md#text-recordings) ne
garde ni les paquets ni les réponses : ce n'est pas du texte.

## Recevoir des fichiers {#downloading}

`download` reçoit ce que l'appareil envoie avec XMODEM ou YMODEM, par exemple
depuis lrzsz sur une carte Linux :

```text
$ sb logs.tar.gz
```

```text
download ymodem
```

### Où vont les fichiers {#where-the-files-go}

| Commande | Écrit |
| --- | --- |
| `download ymodem` | Les fichiers sous leur propre nom, dans `[transfers] dir` |
| `download ymodem ~/dumps/` | Les fichiers sous leur propre nom, dans `~/dumps/` |
| `download xmodem` | Un fichier, nommé par `[transfers] xmodem_name`, dans `[transfers] dir` |
| `download xmodem ~/dumps/` | Pareil, dans `~/dumps/` |
| `download xmodem ~/dumps/flash.bin` | Un fichier, `~/dumps/flash.bin` |

Un chemin est un dossier s'il existe comme tel ou s'il finit par `/` ; un
dossier absent est créé. YMODEM refuse un chemin qui n'est pas un dossier, car
ses fichiers arrivent avec leur nom. `[transfers] dir` est vide par défaut :
c'est alors le dossier où maxicom a été lancé. Voir
[Réglages](settings.md#transfers).

### YMODEM ou XMODEM {#ymodem-or-xmodem}

YMODEM envoie le nom, la taille et la date de chaque fichier : le fichier
ressort exactement comme il était, avec la date de l'appareil, et un seul
`download` prend tout un lot (`sb a b c`). Un nom ne garde que sa dernière
partie, après un `/`, un `\` ou un `:` : l'expéditeur ne peut donc pas choisir
le dossier. `../../.bashrc` est écrit `.bashrc`, `C:fw.bin` est écrit `fw.bin`.
Un nom que Windows réserve à un périphérique (`NUL`, `COM1`, `con.txt`) est
écrit `received.bin`, sur tous les systèmes.

XMODEM n'envoie ni nom ni taille : le fichier garde le remplissage de son
dernier paquet, jusqu'à 1023 octets `0x1A`, et la ligne de progression montre
les octets reçus sans pourcentage. Ne l'utilisez que si l'appareil n'a rien
d'autre.

### Fichiers existants et fichiers partiels {#existing-files-and-partial-files}

Un fichier est écrit comme `<name>.part`, puis reçoit son nom une fois complet.
Un nom déjà pris reçoit un numéro, sans rien écraser : `logs.tar.gz.1`,
`logs.tar.gz.2`. Cela vaut aussi pour un fichier créé sous ce nom pendant le
download : le download prend alors le numéro suivant à la fin.

Un download qui s'arrête au milieu d'un fichier garde son `.part`, et la
notification dit où :
`Stopped receiving logs.tar.gz, kept as /home/me/logs.tar.gz.part: the sender
cancelled`,
ou après votre `cancel`,
`Cancelled: logs.tar.gz, kept as /home/me/logs.tar.gz.part`.

### Démarrer l'expéditeur {#starting-the-sender}

Lancez d'abord l'expéditeur sur l'appareil, puis `download`. Jusqu'au premier
paquet, maxicom demande le fichier avec un `C` toutes les 3 secondes, et ceux-ci
vont à ce qui les lit : si l'expéditeur est lancé après `download`, un prompt de
shell les recevrait. Sans paquet pendant 60 secondes, le download s'arrête avec
`no packet from the sender: is it sending (sb, sx)?`.

Pendant ce temps, le lien appartient au download, comme pour un upload, voir
[Pendant l'envoi](#while-it-runs). Le texte de l'appareil avant le premier
paquet, comme le shell qui renvoie `sb logs.tar.gz`, et après la fin s'affiche
normalement.

Chaque fichier arrivé est nommé dans la notification du transfert,
`Received logs.tar.gz (5546432 bytes)`, et la fin donne le dossier une fois :
`Received logs.tar.gz (5546432 bytes) into /home/me`, ou pour un lot
`Received 3 files (6012345 bytes) into /home/me`.

## La ligne de progression {#the-progress-row}

Pendant qu'un fichier passe, une ligne en bas de la vue montre sa progression :

```text
 ⇡ kernel.itb YMODEM [█████████░░░░░░░░░░░░░░░░░░░░░]  32%  1.7M/5.3M  11K/s  ETA 5:35  2 retries   ✕
```

| Partie | Montre |
| --- | --- |
| `⇡ kernel.itb` | Le fichier, `⇡` envoyé à l'appareil, `⇣` reçu de lui |
| `YMODEM` | Le protocole, pour un upload ou un download |
| La jauge et le pourcentage | Ce qui est passé. Pour un upload, ce que le récepteur a confirmé. Un download XMODEM n'a pas de taille, donc ni l'un ni l'autre. |
| `1.7M/5.3M` | Les octets passés et la taille du fichier |
| `11K/s`, `ETA 5:35` | Le débit jusqu'ici et le temps restant à ce débit. Pour un protocole, compté à partir de la première demande ou du premier paquet de l'autre côté. |
| `2 retries` | Les paquets renvoyés, s'il y en a eu |
| `✕` | Un clic arrête le transfert |

Sur un écran étroit, la ligne retire ses parties une à une : d'abord les paquets
renvoyés, puis le temps restant, le débit, les tailles et le protocole, et la
jauge en dernier.

La ligne est juste au-dessus de la barre d'état, qui ne bouge pas. Une barre de
recherche ouverte pendant un transfert se met par-dessus.

`ui.transfer_row = false` dans `config.toml` la cache. Une notification dit
alors quand le transfert démarre et attend l'autre côté, ce que la ligne fait
sinon. La barre d'état peut aussi montrer le transfert, avec `{send_file}`,
`{send_percent}`, `{send_rate}` et `{send_eta}`, voir [Barre
d'état](status-bar.md#variables).

## Arrêter un transfert {#stopping-a-transfer}

`cancel`, ou un clic sur le `✕` de la ligne, l'arrête et abandonne le reste de
la ligne de commande qui l'attendait. Un upload ou un download dit aussi à
l'autre côté de s'arrêter. Détacher le lien, le perdre ou lancer un replay
l'arrête aussi, avec la ligne de commande qui l'attendait.

La notification distingue votre arrêt d'un échec. Une annulation dit
`Cancelled`, comme avertissement : `Cancelled: fw.bin at 32%`, ou pour un
download `Cancelled: logs.tar.gz, kept as /home/me/logs.tar.gz.part`. Un échec
dit `Stopped`, comme erreur, avec la raison : voir ci-dessous.

## Quand un upload échoue {#when-an-upload-fails}

La notification dit pourquoi : `Stopped sending <file> at <n>%: <why>`.

| Raison | Signification |
| --- | --- |
| `no NAK or C from the receiver: is it waiting (loady, loadx, rx)?` | Rien n'a demandé le fichier en 60 secondes |
| `the receiver cancelled` | Le récepteur a abandonné : Ctrl-C dans U-Boot, un disque plein, un timeout de son côté |
| `too many retries` | Un paquet a été refusé ou est resté sans réponse 10 fois : une ligne bruitée, un mauvais baud rate, le contrôle de flux |
| `the receiver stopped answering` | YMODEM : pas de nouvelle demande après l'en-tête ou la fin du fichier |
| `the write failed`, `the link closed` | Le lien a disparu |

Un récepteur qui refuse sans cesse des paquets indique souvent une ligne qui
perd des octets : essayez un baud rate plus bas, ou le contrôle de flux si les
deux côtés l'ont.

## Quand un download échoue {#when-a-download-fails}

La notification dit pourquoi :
`Stopped receiving <file>, kept as <part>: <why>`, ou `Stopped receiving: <why>`
avant le premier fichier.

| Raison | Signification |
| --- | --- |
| `no packet from the sender: is it sending (sb, sx)?` | Rien n'est arrivé en 60 secondes |
| `the sender cancelled` | L'expéditeur a abandonné : Ctrl-C sur l'appareil, un timeout de son côté |
| `too many retries` | 10 paquets abîmés ou manquants de suite : une ligne bruitée, un mauvais baud rate |
| `a block came out of order` | Les deux côtés se sont perdus ; maxicom a dit à l'expéditeur de s'arrêter |
| `the sender stopped answering` | YMODEM : rien après la demande des données ou du fichier suivant |
| `write error: <reason>` | Le fichier n'a pas pu être écrit : un disque plein, un dossier où vous ne pouvez pas écrire |

## ZMODEM et Kermit {#zmodem-and-kermit}

maxicom ne fait ni ZMODEM ni Kermit. Pour les utiliser, laissez le port à un
autre programme le temps du transfert :

1. Détachez le lien avec `Ctrl-a D`, voir [Détacher et
   rattacher](links.md#detach-and-attach).
2. Lancez le transfert dans un autre terminal, par exemple
   `sz kernel.itb < /dev/ttyUSB0 > /dev/ttyUSB0` une fois `rz` lancé sur
   l'appareil, ou `rz < /dev/ttyUSB0 > /dev/ttyUSB0` après `sz` sur l'appareil.
3. `Ctrl-a D` à nouveau rouvre le port, avec l'écran comme vous l'avez laissé.
