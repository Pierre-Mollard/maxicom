# Venir de minicom {#coming-from-minicom}

Vous pouvez lancer maxicom comme vous lancez minicom :
`maxicom -D /dev/ttyUSB0 -b 115200`. Le préfixe est `Ctrl-a`, et quand maxicom a
la même fonction, il utilise la touche de minicom.

Toutes les touches peuvent être changées dans `keymap.toml` ; supprimez le
fichier pour retrouver celles-ci. Attention, `c` et `C` (Shift-c) sont deux
touches différentes, voir [comment les touches sont
écrites](introduction.md#how-keys-are-written).

L'écran est disposé comme celui de minicom : le texte de l'appareil, et une
barre d'état en dessous. Les [bordures](settings.md#borders) visibles sur
certaines captures de ce guide sont absentes tant que vous ne les activez pas.

## Touches {#keys}

| `Ctrl-a` + | minicom           | maxicom                                         |
| ---------- | ----------------- | ----------------------------------------------- |
| `z`        | aide              | aide                                            |
| `x`, `q`   | quitter           | quitter                                         |
| `o`        | configurer        | réglages (aussi `s`)                            |
| `p`        | réglages série    | réglages de ligne                               |
| `d`        | annuaire          | liens enregistrés et ports série                |
| `e`        | local echo        | local echo                                      |
| `w`        | line wrap         | retour à la ligne du mode ligne (voir plus bas) |
| `u`        | ajouter CR        | add CR : un LF seul est lu CR LF                |
| `a`        | ajouter LF        | add LF : un CR seul est lu CR LF                |
| `l`        | capture on/off    | enregistrer : texte ou complet                  |
| `c`        | effacer l'écran   | effacer, l'historique reste au-dessus           |
| `f`        | envoyer un break  | envoyer un break                                |
| `h`        | raccrocher        | impulsion DTR, redémarre la plupart des cartes  |
| `b`        | scrollback        | mode copie (aussi `[`)                          |
| `Ctrl-a`   | envoyer Ctrl-a    | envoyer Ctrl-a                                  |
| `t`        | réglages terminal | timestamps                                      |

### Touches que minicom n'a pas {#keys-minicom-doesnt-have}

| `Ctrl-a` + | Effet |
| --- | --- |
| `m` | Passer du mode ligne au mode terminal, et inversement |
| `j` | Sauvegardes de session |
| `D` | Détacher / rattacher le lien |
| `O` | Encodage du texte |
| `/` / `?` | Chercher vers l'avant / vers l'arrière |
| `0` / `$` | Pan au début / à la fin de la ligne |
| `:` | Ligne de commande |
| `T` | Triggers |
| `U` | Activer ou non le trigger u-boot |
| `L` | Quitter un replay et revenir au lien en direct |
| `W` | Taille du terminal |
| `E` | Adapter l'émulateur à la vue |
| `k` / `K` | Capture d'écran, en couleurs / en texte |
| `B` | Panneau des octets bruts |
| `<` / `>` | Taille du panneau des octets bruts |
| `M` | Souris on / off |
| `C` | Effacer l'historique |
| `n` / `N` | Fermer la notification du haut / toutes |
| `r` | Recharger la configuration |

`Ctrl-a z` les liste toutes.

## Options et fichiers {#options-and-files}

| minicom               | maxicom                                       |
| --------------------- | --------------------------------------------- |
| `-D, --device`        | pareil, ou le port seul : `maxicom COM3`      |
| `-b, --baudrate`      | pareil, avec `--bits`, `--parity`…            |
| `-C, --capturefile`   | le texte reçu dans ce fichier                 |
| `-H, --displayhex`    | le panneau des octets bruts en hexa           |
| `-R, --remotecharset` | utf8, ascii, cp437 ou latin1                  |
| `-v, --version`       | pareil                                        |
| `minicom board`       | `maxicom board`, un lien enregistré           |
| `minirc.dfl`          | `[link]` dans `config.toml`                   |
| `~/.dialdir`          | `links.toml` dans le dossier de configuration |

## Ce qui change {#what-differs}

### Le contrôle de flux est désactivé {#flow-control-is-off}

minicom active RTS/CTS par défaut ; maxicom désactive le contrôle de flux, car
la plupart des cartes USB-UART ne câblent pas ces lignes.

### Pas d'appareil par défaut {#no-default-device}

Si vous ne donnez pas d'appareil, maxicom s'ouvre sur le répertoire. S'il n'y a
ni lien enregistré ni port série, il s'ouvre sur un popup « No device », où vous
pouvez quand même parcourir vos sessions passées.

### L'annuaire, ce sont les liens enregistrés {#the-dialing-directory-is-saved-links}

Ses entrées sont des liens enregistrés : un port ou un lien TCP, avec ses
réglages de ligne. Vous les modifiez dans l'application. `links.toml` est
réécrit en entier à chaque enregistrement : ses commentaires sont perdus. Un
même fichier peut servir à plusieurs machines. Voir [Liens
enregistrés](saved-links.md).

### Le terminal revient toujours à la ligne {#the-terminal-always-wraps}

Par défaut, minicom ne revient pas à la ligne, `-w` l'active ; maxicom le fait
toujours, comme xterm. Il n'y a pas de `-w`, et `Ctrl-a w` ne change que le
retour à la ligne du mode ligne.

### Backspace envoie DEL {#backspace-sends-del}

Le Backspace de minicom envoie BS (`08`), celui de maxicom DEL (`7f`), comme
xterm. Pour un appareil qui attend BS, mettez `backspace = "bs"` dans
`[terminal_mode]`, voir [Backspace](terminal-mode.md#backspace).

### Certaines touches envoient d'autres codes {#some-keys-send-other-codes}

En mode terminal, maxicom envoie les codes de xterm. La plupart des touches
envoient les mêmes octets que minicom, sauf celles-ci :

| Touche | minicom | maxicom |
| --- | --- | --- |
| Backspace | `08` | `7f` (voir plus haut) |
| Home | `ESC [ 1 ~` | `ESC [ H` |
| End | `ESC [ 4 ~` | `ESC [ F` |
| F5 | `ESC [ 1 6 ~` | `ESC [ 1 5 ~` |

Un appareil qui ne connaît que les codes Home et End de minicom ne verra pas ces
touches. Le code F5 de minicom n'est envoyé par aucune touche de xterm.

### Fins de ligne reçues {#received-newlines}

Avec add LF activé, minicom affiche une ligne vide après chaque ligne finie par
CR LF : il ajoute un LF à celui de l'appareil. maxicom garde ce CR LF comme un
seul saut de ligne, voir [Fins de ligne
reçues](encoding-and-newlines.md#received-newlines).

Les deux autres contrôles de ligne sont lus comme dans xterm : la tabulation
verticale (`0B`) et le form feed (`0C`) descendent d'une ligne. minicom ignore
la tabulation verticale, et efface l'écran sur un form feed.

### Octets qui ne sont pas du texte valide {#bytes-that-arent-valid-text}

maxicom affiche un `�` pour chaque caractère cassé, et ne cache jamais le texte
valide autour. minicom affiche parfois un seul `�` pour plusieurs caractères
cassés de suite, perd le caractère valide qui suit un caractère cassé, ou met le
`�` après la tabulation suivante. Voir [Octets qui ne sont pas du texte
valide](encoding-and-newlines.md#bytes-that-arent-valid-text).

Les caractères de contrôle C1 (`80` à `9F` en `latin1`, `C2 80` à `C2 9F` en
`utf8`) ne sont pas affichés : minicom les dessine comme des caractères.

### Couleurs et séquences d'échappement {#colors-and-escape-sequences}

maxicom affiche les couleurs sans aucune option (minicom a besoin de `-c on`),
avec 256 couleurs, true color, dim et italique. Les séquences que minicom ne
connaît pas sont cachées au lieu d'être affichées : un titre de fenêtre
(`ESC ] 0 ; title BEL`) ou un soft reset ne laisse pas de texte à l'écran.

### Local echo montre le texte que vous tapez {#local-echo-shows-the-text-you-type}

Avec local echo activé, les deux montrent ce que vous tapez, avec Enter comme
nouvelle ligne et Backspace qui recule. minicom passe aussi les flèches et les
touches de fonction à son écran, donc son curseur bouge ; maxicom les laisse de
côté.

### Transferts de fichiers {#file-transfers}

L'upload (`Ctrl-a s`) et le download (`Ctrl-a r`) de minicom lancent `sx`, `sb`,
`sz` et leurs récepteurs. maxicom a XMODEM et YMODEM intégrés, avec une barre de
progression : `upload ymodem <file>` et `download ymodem` sur la ligne de
commande (`Ctrl-a :`), alors que `Ctrl-a s` ouvre les réglages. Il n'y a ni
ZMODEM ni Kermit : détachez le lien et lancez vous-même `sz` ou `rz`. Voir
[Transferts de fichiers](file-transfers.md).

### Pas de runscript {#no-runscript}

Il n'y a ni shell, ni runscript, ni numérotation de modem. maxicom ne lance
jamais un autre programme, et n'envoie que ce que vous tapez, mettez sur une
touche, armez ou autorisez un programme à envoyer. Pour les prompts de boot,
utilisez les [triggers](triggers.md) et des commandes nommées sur des touches
(`dtr`, `send`, `break`...), voir [Ligne de commande](command-line.md).

Ce que fait le runscript de minicom, `send`, `expect` et leurs timeouts, un
script à vous le fait avec l'API de maxicom, dans le langage de votre choix : un
script shell avec `maxicom cli`, ou Python avec le client du dépôt de maxicom.
Là où runscript tourne dans minicom, le script tourne à côté de maxicom, pendant
que vous regardez la session. Voir [Scripts](scripting.md).

| runscript | maxicom |
| --- | --- |
| `send "text"` | `maxicom cli 'send "text\r"'`, ou `client.send(b"text\r")` en Python |
| `expect { "login:" }` | `wait-for login:` sur la ligne de commande, ou `client.expect("login:")` |
| `timeout 30` | `wait-for-ms 30000 login:`, ou `client.expect("login:", timeout=30)` |
| `if`, `goto`, `gosub` | Le langage de votre script |
| `! command` | C'est votre script qui la lance : maxicom ne démarre jamais de programme |
