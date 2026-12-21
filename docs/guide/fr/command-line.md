# Ligne de commande {#command-line}

`Ctrl-a :` ouvre un prompt `:` où vous tapez des commandes. Enter lance la
ligne. Esc cache la liste de complétion si elle est affichée, et ferme le prompt
sinon.

Toutes les actions des [raccourcis clavier](keybindings.md#actions) sont des
commandes (`toggle-local-echo`, `record`...), et la ligne de commande en ajoute
d'autres qui prennent des arguments (`send`, `open`, `baud`...). À la différence
de l'action d'une touche, une commande attend son tour : voir [Actions et
commandes](keybindings.md#actions-and-commands). Plusieurs commandes
s'enchaînent avec `;` :

```text
dtr off; sleep 100; dtr on
```

Si une ligne contient une commande inconnue ou un mauvais argument, rien n'est
lancé : l'erreur s'affiche et le prompt reste ouvert pour que vous la corrigiez.

Cette page liste toutes les commandes. Celles qui appartiennent à un sujet,
comme `baud` ou `replay`, sont aussi expliquées dans leur chapitre, dont chaque
section donne le lien. Celles qui n'existent que comme commandes, comme `send`,
`mash` ou `dtr`, sont expliquées ici.

![La ligne de commande après avoir tapé re, avec les commandes correspondantes et leur aide](../images/command-line.png)

## Écrire les arguments {#writing-arguments}

- Mettez entre guillemets un argument qui contient des espaces.
- `"..."` comprend les échappements `\r`, `\n`, `\t` et `\xNN`.
- `'...'` est pris tel quel.
- Un chemin ou une adresse garde ses `\` comme tapés, pour Windows :
  `replay C:\Users\me\boot.raw`, `open \\.\COM10`. Là, `\` échappe toujours un
  espace.

## Complétion {#completion}

Pendant que vous tapez, les complétions du mot avant le curseur sont listées :
les noms des commandes avec leur aide, puis les valeurs que l'argument accepte.
L'usage et l'aide complète de la commande sélectionnée s'affichent sous la
liste.

- Tab, Shift-Tab, Up et Down mettent chaque complétion en place tour à tour,
  tout comme Ctrl-n et Ctrl-p.
- La molette fait défiler la liste.
- Une complétion unique, ou un clic sur l'une d'elles, est prise avec un espace
  après.

Une ligne vide, ou une ligne rappelée de l'historique, ne liste rien tant que
vous n'appuyez pas sur Tab (qui liste sans choisir) ou ne tapez pas.

## Historique {#history}

Quand aucune liste n'est affichée, Up et Down (ou Ctrl-p et Ctrl-n, comme dans
un shell) parcourent les lignes lancées, les plus récentes d'abord, jusqu'à
revenir à la ligne en cours. Seules les lignes qui commencent par ce que vous
avez tapé sont montrées : tapez `send`, puis Up, pour parcourir les lignes
`send`.

`history_size`, dans `[command_line]` (`100` par défaut), dit combien de lignes
garder, et un rechargement l'applique tout de suite. L'historique ne dure que le
temps de la session.

## Commandes {#commands}

### Envoyer des données {#sending-data}

| Commande | Effet |
| --- | --- |
| `send <text>` | Envoie le texte tel quel, ses échappements devenant des octets : `send AT\r`, `send "hello world\r\n"` |
| `send-hex <bytes>` | Envoie des octets écrits en hexa, sans espaces : `send-hex 0d0a` |
| `send-line <text>` | Envoie le texte et la fin de ligne qu'Enter envoie en mode ligne (`tx_eol`), dans les deux modes : `send-line "ls -l"`. `send-line ""` envoie la fin de ligne seule. |
| `send-file <path> [line-delay-ms]` | Envoie un fichier tel quel, voir plus bas |
| `upload <xmodem\|xmodem-1k\|ymodem> <path>` | Envoie un fichier à un récepteur comme le `loady` de U-Boot, voir plus bas |
| `download <xmodem\|ymodem> [path]` | Reçoit les fichiers que l'appareil envoie (`sb`, `sx`), voir plus bas |

#### Envoyer un fichier {#sending-a-file}

`send-file` envoie le fichier tel quel, au rythme du baud rate et du framing (10
bits par octet en 8N1, 12 en 8E2). Avec un délai, il attend ce temps après
chaque ligne, pour un appareil sans contrôle de flux.

`upload` l'envoie avec XMODEM ou YMODEM, à un récepteur qui vérifie chaque
paquet : `loady` et `loadx` de U-Boot, `rx`, `rb`. Il attend que le récepteur
demande le fichier, lancé avant ou après lui.

`download` reçoit ce que l'appareil envoie avec XMODEM ou YMODEM, dans
`[transfers] dir` ou le dossier donné.

Tous montrent leur progression sur une ligne au-dessus de la barre d'état, et
`cancel` les arrête. Le reste de la ligne attend le fichier :
`send-file a; send b` envoie `b` une fois le fichier passé. Voir [Transferts de
fichiers](file-transfers.md).

### Lignes de contrôle et break {#control-lines-and-break}

| Commande | Effet |
| --- | --- |
| `dtr on\|off` | Règle la ligne DTR |
| `rts on\|off` | Règle la ligne RTS. Refusé avec le contrôle de flux matériel, car c'est alors le driver qui pilote RTS. |
| `break [ms]` | Tient la ligne en break, 250 ms par défaut. Le reste de la ligne de commande attend sa fin. |

`true` / `false` et `1` / `0` marchent aussi.

### Réglages du port {#port-settings}

| Commande | Effet |
| --- | --- |
| `baud <rate>` | Règle le baud rate |
| `framing <8N1>` | Règle les bits de données, la parité et les bits de stop |
| `flow none\|hw\|sw` | Règle le contrôle de flux |

Elles marchent comme le [popup des réglages de ligne](links.md#line-settings).
Sur un port détaché, elles sont gardées pour sa prochaine ouverture.

Les lignes de contrôle, `break` et ces trois commandes demandent un port série
ou un lien RFC 2217 : un lien TCP raw ou telnet (dont le pont possède les lignes
et les réglages) et un replay les refusent.

### Quand le port n'est pas ouvert {#while-the-port-isnt-open}

Quand le port est détaché, perdu ou en train de se reconnecter, `send`,
`send-file`, `upload`, `download` et les lignes de contrôle sont refusés.
`baud`, `framing` et `flow` sont gardés pour sa prochaine ouverture.

### Changer de lien {#switching-links}

`open <name | address>` passe à un autre lien, comme si vous le choisissiez dans
le [répertoire](directory.md). Voir [Changer de lien](links.md#switching-links).

```text
open board                      # un lien enregistré, avec ses réglages de ligne
open /dev/ttyUSB1               # un autre port, réglages de ligne en cours gardés
open tcp://192.168.1.50:4000    # un lien TCP
open file://boot.raw            # un replay
```

- Un nom enregistré est cherché avant un appareil.
- Une mauvaise adresse est refusée avant que la ligne soit lancée.
- Elle complète les liens enregistrés, les schémas et les ports série listés par
  le système, puis les chemins après `file://` ou un `/`.
- Le reste de la ligne attend que le lien soit ouvert : `open COM4; send AT\r`.
  Sans réponse au bout d'un moment (deux fois le timeout de connexion), le reste
  de la ligne n'est pas lancé.
- Si le port ne s'ouvre pas, le lien précédent revient, avec son écran comme il
  était.
- Un autre appareil commence sur un écran vide, avec sa dernière session
  restaurée et sa propre sauvegarde (voir [Restauration](capture.md#restore)).
  Avec `restore = "ask"`, le reste de la ligne attend votre réponse.

`toggle-attach` détache et rattache le lien, comme `Ctrl-a D`. Dans une ligne,
`attach` et `detach` sont plus sûrs : ils ne font rien quand le lien est déjà
rattaché ou détaché, donc jamais l'inverse de ce que vous vouliez. `attach` (et
`toggle-attach` quand il rattache) attend que le lien s'ouvre, comme `open` ; si
ce n'est pas possible, le reste de la ligne n'est pas lancé.

### Replay {#replay}

| Commande | Effet |
| --- | --- |
| `replay <path> [delay-ms]` | Rejoue un enregistrement à la place du lien, en attendant `delay-ms` (0 à 10000, aucun par défaut) entre les buffers. Identique à `open file://path`. |
| `replay-stop` | Revient au lien en direct |
| `replay-pause` / `replay-resume` | Met en pause / reprend |
| `replay-speed <delay-ms>` | Change le délai |
| `replay-restart` | Le rejoue depuis le début |
| `replay-at <session> <offset>` | Charge une session du [dossier des sessions](capture.md#session-backup) jusqu'à la ligne située à `offset` dans son `.raw`, et rien après : la `session` et l'`offset` d'un [résultat de recherche](#searching-the-sessions) |

Voir [Replay](capture.md#replay). Un [replay de
groupe](capture.md#replaying-a-group) est chargé d'un coup, donc seul
`replay-stop` s'y applique, tout comme à [un replay jusqu'à un
résultat](capture.md#replaying-up-to-a-search-hit).

### Chercher dans les sessions {#searching-the-sessions}

```text
search-sessions [filters] <text>...
search-sessions-back [filters] <text>...
search-sessions-page <forward|backward> <from> <count> [filters] <text>...
```

Ces commandes cherchent, dans toutes les sauvegardes de session, les lignes qui
contiennent un texte, comme la [recherche de la liste des
sessions](capture.md#searching-the-sessions) : les octets reçus, sans les
séquences d'échappement, sans tenir compte de la casse. `search-sessions` part
de la session la plus ancienne, depuis son début ; `search-sessions-back` de la
plus récente, depuis sa fin. Les deux donnent les 50 premiers résultats.
`search-sessions-page` donne `count` résultats (500 au plus) à partir du
résultat numéro `from`, pour un programme qui en parcourt beaucoup.

Les mots avant le texte limitent les sessions lues :

| Filtre | Garde |
| --- | --- |
| `device:<port>` | Les sessions d'un appareil, par le nom que lui donnent les résultats : `ttyUSB0`, `COM3`, `192.168.1.20_2217`. La casse est ignorée |
| `since:<period>` | Les sessions commencées à partir du premier jour de la période |
| `until:<period>` | Les sessions commencées jusqu'au dernier jour de la période |
| `in:<period>` | Les deux à la fois : les sessions commencées pendant la période |

Une période est un jour, `2026-11-19`, une semaine ISO, `2026-W47` (du lundi au
dimanche), ou un mois, `2026-11`, dans votre heure locale. Le texte commence au
premier mot qui n'est pas un filtre : `brownout:` ou `http://x` sont donc
cherchés tels quels.

```text
search-sessions brownout
search-sessions device:ttyUSB0 since:2026-11 Guru Meditation
search-sessions-back in:2026-W48 rst:
```

Tapée par vous, la recherche lit les fichiers pendant que vous continuez : le
reste de la ligne est lancé tout de suite, et la réponse s'ouvre dans un popup
une fois prête. Un popup déjà ouvert garde sa place, et une notification dit
alors combien il y a de résultats. Une nouvelle recherche de votre part remplace
celle encore en cours, et `cancel` l'arrête.

Depuis un [programme](api.md) ou un trigger, la ligne attend la réponse :
`text`, les filtres donnés (`device`, `since`, `until`), `direction`, `from`,
`total` (tous les résultats), `cut` (d'autres résultats après ceux donnés),
`sessions` (combien ont été lues), et `hits`. Chaque résultat a sa `session` (le
nom du dossier de la session), son `name` si elle en a un, son `device`,
`offset` et `end` (où est la ligne dans le `.raw` de la session), son `time`
(quand elle est arrivée, en UTC, si c'est connu) et sa `line`. `replay-at` avec
la `session` et l'`offset` d'un résultat le montre.

### Liens enregistrés {#saved-links}

| Commande | Effet |
| --- | --- |
| `link-save [name]` | Enregistre le lien en cours dans `links.toml`, sous le nom de son adresse si vous n'en donnez pas (`ttyUSB0`) |
| `link-delete <name>` | Supprime un lien enregistré ; les noms se complètent |

Les deux refusent ce que le [répertoire](directory.md) refuse, et arrêtent le
reste de la ligne. Voir [Liens enregistrés](saved-links.md).

### Nommer la session {#naming-the-session}

| Commande | Effet |
| --- | --- |
| `session-name [text]` | [Nomme](capture.md#naming-a-session) la session en cours, entre guillemets s'il y a des espaces ; sans texte, enlève son nom |

Sans session en cours, elle refuse, et arrête le reste de la ligne.

### Enregistrement {#recording}

| Commande | Effet |
| --- | --- |
| `record-start full\|text [path]` | Lance un enregistrement sans le dialogue : `full` dans le dossier `path`, `text` dans `path.log`. Sans chemin, le nom du dialogue dans `capture.dir`. |
| `record-stop` | Arrête l'enregistrement. Ne fait rien s'il n'y en a pas. |

Un seul enregistrement tourne à la fois : `record-start` refuse s'il y en a déjà
un, et arrête le reste de la ligne. `record` ouvre le dialogue, comme
`Ctrl-a l`. Voir [Enregistrements](capture.md#recordings).

### Réglages {#settings}

| Commande | Effet |
| --- | --- |
| `set <setting> <value>` | Donne une valeur à un réglage, avec les noms de `get` : `on\|off` pour un interrupteur, `set line-wrap char`. Ne fait rien s'il l'a déjà. Les valeurs se complètent. |
| `mode line\|terminal` | Passe en mode ligne ou terminal. Ne fait rien si c'est déjà le cas. |
| `encoding utf8\|ascii\|cp437\|latin1` | Dit comment lire les octets reçus |
| `resize <rows> <cols>` | Règle la taille du terminal, de 1 à 9999 chacun, comme le popup `Ctrl-a W`. `term-size` la lit. |

Voir [Donner directement une valeur](settings.md#setting-a-value-directly) et
[Encodage du texte](encoding-and-newlines.md#text-encoding).

### Lire l'état {#reading-the-state}

Ces commandes lisent l'état de maxicom et ne changent rien. Elles servent
surtout aux scripts, et vous pouvez aussi les lancer.

| Commande | Effet |
| --- | --- |
| `status` | Montre le lien (son nom, son type, son état, son baud rate, son framing et son contrôle de flux), DTR et RTS, le mode, l'encodage, les octets reçus et envoyés, l'enregistrement, la sauvegarde de session, le fichier en cours d'envoi, les profils posés et les lignes en cours |
| `get [setting]` | Montre la valeur d'un réglage, ou de tous |
| `raw [from] [count]` | Montre les derniers octets reçus en hexa et en texte, 4096 par défaut, en sautant les `from` plus récents |
| `raw-since <offset> [count]` | Montre les octets reçus à partir d'une position |
| `raw-time <offset>` | Montre quand l'octet situé à une position est arrivé, à la milliseconde |
| `history [from] [count]` | Montre les dernières lignes de l'historique du mode ligne |
| `history-since <line> [count]` | Montre les lignes du mode ligne à partir d'un numéro, comme un script les suit |
| `partial-line` | Montre la ligne du mode ligne encore en train d'arriver |
| `comment-list` | Montre les [commentaires](comments.md) : leur ligne, leur auteur, leur texte |
| `history-size` | Montre combien de lignes contient l'historique, et combien sa limite et l'effacement en ont supprimé |
| `rows [text\|colors] [from] [count]` | Montre les dernières rangées du terminal montées dans le scrollback |
| `rows-since <row> [count] [text\|colors]` | Montre les rangées du terminal montées à partir d'un numéro |
| `screen [text\|colors]` | Montre l'écran du terminal, en texte ou avec ses couleurs |
| `term-size` | Montre les rangées et les colonnes du terminal |
| `cursor` | Montre la rangée et la colonne du curseur du terminal, et s'il est visible |
| `matches <text> [line\|terminal] [count]` | Montre où se trouve un texte, sans tenir compte de la casse, comme une recherche |
| `matches-bytes <hex> [line\|terminal] [count]` | Montre où se trouvent des octets, écrits en hexa comme `1b 5b` |
| `selection` | Montre la sélection du mode copie : ses extrémités et son texte |
| `commands [name]` | Liste toutes les commandes avec leur aide, ou en détaille une |
| `event-log [from] [count] [kind]...` | Montre les derniers [événements](protocol.md#events), en sautant les `from` plus récents, seulement des types nommés |
| `event-log-since <seq> [count] [kind]...` | Montre les événements après le numéro `seq`, pour un script qui interroge régulièrement |

La réponse s'ouvre dans un popup, une ligne par élément. Enter ou `c` copie la
ligne sélectionnée, `a` toute la réponse. Aucune touche ne les lance par
défaut : mettez-en une dans `keymap.toml` si vous vous en servez souvent, voir
[Actions et commandes](keybindings.md#actions-and-commands). Dans la ligne d'un
trigger ou d'un profil, elles ne font rien.

#### Octets, lignes et rangées {#bytes-lines-and-rows}

Ce que l'appareil a envoyé peut se lire de trois façons. Chacune est numérotée,
pour qu'un script reprenne là où il s'est arrêté :

| Quoi | Numéroté par | Les derniers | À partir d'un numéro | Encore en train de changer |
| --- | --- | --- | --- | --- |
| Les octets reçus | Position | `raw` | `raw-since` | Rien : un octet est définitif |
| Les lignes du mode ligne | Numéro de ligne | `history` | `history-since` | `partial-line` |
| Les rangées du terminal montées dans le scrollback | Numéro de rangée | `rows` | `rows-since` | `screen` |

Un numéro ne change jamais et n'est jamais donné deux fois. Une position compte
tous les octets reçus, un numéro de ligne toutes les lignes, un numéro de rangée
toutes les rangées montées, y compris ceux supprimés depuis : quand les plus
anciens partent, au-delà de la limite ou après un effacement de l'historique,
les autres gardent leur numéro. Le compte commence avec l'écran de l'appareil :
changer d'appareil ou lancer un replay repart de 0.

Toutes les réponses commencent de la même façon :

| Champ | Contenu |
| --- | --- |
| `oldest` | Le premier numéro encore gardé |
| `newest` | Le numéro que recevra le prochain : `raw-since`, `history-since` ou `rows-since` à partir de lui donne la suite |
| `cut` | `true` quand quelque chose manque avant le premier donné : des plus anciens gardés mais au-delà de `count`, ou, à partir d'un numéro, des éléments supprimés avant votre demande |

Ensuite, `raw` donne `start`, la position de son premier octet, et les octets,
avec les échappements de leur texte écrits comme `send` les lit (`\r`, `\x1b`).
`history` donne ses lignes, chacune avec son numéro, son heure si elle est
connue et son texte. `rows` donne ses rangées, chacune avec son numéro, son
texte, et `wrapped` quand le terminal y a coupé une longue ligne qui continue
sur la rangée suivante.

#### Trouver un texte {#finding-a-text}

`matches` trouve un texte comme une recherche, sans tenir compte de la casse et
sans ouvrir la recherche : en mode ligne, les lignes telles que le mode
d'affichage les montre ; en mode terminal, les rangées du scrollback puis celles
de l'écran. Elle lit le mode affiché sauf si vous en nommez un, et elle est
refusée si ce mode n'est pas alimenté. `matches-bytes` trouve des octets parmi
ceux avec lesquels chaque ligne est arrivée, écrits en hexa comme dans la
recherche (`1b 5b`, `1b5b` ou `0x1b`) ; en mode terminal, elle les cherche dans
le texte des rangées.

Elle donne le nombre trouvé (`total`) et les `count` plus récents (50 par
défaut, 500 au plus), les plus anciens d'abord, avec `cut` quand de plus anciens
manquent. Chacun a son numéro de ligne comme `history-since` le compte (`line`)
ou son numéro de rangée comme `rows-since` le compte (`row`), sa colonne en
caractères à partir de 0 (`col`), et le texte où il a été trouvé. Les rangées de
l'écran sont numérotées à la suite du scrollback : un résultat qui s'y trouve
n'est donc peut-être pas encore dans `rows` :

```text
matches error
matches-bytes '1b 5b 32 4a' terminal 5
```

#### Rangées montées dans le scrollback {#rows-that-scrolled-up}

`rows` et `rows-since` ne donnent que les rangées montées dans le scrollback.
Celles encore à l'écran peuvent être réécrites : c'est `screen` qui les lit.
Tant qu'un programme plein écran utilise l'alternate screen, rien ne monte et le
scrollback ne peut pas être lu dessous : `rows` et `rows-since` ne donnent
aucune rangée jusqu'à sa fin.

`colors` garde les couleurs en séquences d'échappement, comme `screen colors`.
Dans `rows-since`, il vient après le nombre : `rows-since 120 50 colors`.

#### La ligne encore en train d'arriver {#the-line-still-coming-in}

`partial-line` donne la ligne dont le mode ligne n'a pas encore vu la fin : le
numéro qu'elle aura une fois finie, l'heure où elle a commencé et son texte
jusqu'ici. Un prompt qui attend votre saisie est là, car sa fin de ligne n'est
jamais venue. Quand rien n'arrive, son texte est vide.

#### Quel mode répond {#which-mode-answers}

Les octets sont gardés quel que soit le mode : `raw` et `raw-since` répondent
donc toujours. Les autres getters appartiennent à un mode : `history`,
`history-since`, `partial-line` et `history-size` au mode ligne, `rows`,
`rows-since`, `screen` et `cursor` au mode terminal. Quand ce mode ne reçoit pas
les octets (désactivé par `disabled_mode`, ou caché avec
`dual_mode_buffering = "active_only"`), ils échouent et disent pourquoi, plutôt
que de montrer ce qu'il contenait avant.

#### Les réglages par leur nom {#settings-by-name}

`get` nomme les réglages comme `set`, et donne aussi le nom des autres. Un
réglage à deux valeurs affiche `true` ou `false`. Les autres affichent leur
valeur comme `settings.toml` l'écrit, par exemple `word` ou `grow_only`.

| Nom | Réglage |
| --- | --- |
| `mode`, `encoding`, `local-echo`, `timestamps`, `mouse`, `answer-queries`, `byte-trace`, `add-cr`, `add-lf`, `show-comments` | Comme `mode`, `encoding` et `set` les prennent |
| `line-wrap`, `indent-wrap`, `prefix-place`, `display-mode`, `display-raw`, `tx-eol` | Le retour à la ligne, les repères, l'affichage, la vue brute et la fin de ligne du mode ligne |
| `size-mode`, `backspace` | Le mode de taille du mode terminal et son octet Backspace |
| `plot` | La courbe affichée, `off` s'il n'y en a pas |

#### Les lignes, et combien {#lines-and-how-many}

`history` donne 50 lignes par défaut et 500 au plus. Il compte à partir de la
plus récente : `history 0 10` donne les 10 dernières, et `history 10 10` les 10
d'avant. `history-since 120` donne les lignes à partir du numéro 120, 50 par
défaut aussi. `rows` et `rows-since` comptent de la même façon, avec le format
en premier dans `rows` : `rows text 0 10` donne les 10 dernières rangées.

`history-size` donne le nombre de lignes de l'historique, celles que sa limite a
supprimées (`dropped`) et celles que l'effacement de l'historique a retirées
(`cleared`).

`notifications` prend les mêmes `[from] [count]` dans la ligne d'un trigger ou
d'un profil, voir plus bas.

#### DTR et RTS {#dtr-and-rts}

`status` donne le dernier niveau que maxicom a mis sur chaque ligne depuis
l'ouverture du lien : `on` ou `off`, venu des réglages `dtr` et `rts` du lien à
l'ouverture, ou des commandes `dtr` et `rts` depuis. `unset` veut dire que
maxicom n'y a pas touché : elle est comme le système l'a laissée. Avec le
contrôle de flux matériel, RTS appartient au driver et reste `unset`. Un réglage
`dtr` ou `rts` changé pendant que le lien est ouvert compte à partir de la
prochaine ouverture.

#### Les popups qui répondent {#popups-that-answer}

`marks`, `triggers`, `notifications`, `clients`, `profiles`, `help`, `sessions`
et `directory` ouvrent leur popup pour vous. Dans la ligne d'un trigger ou d'un
profil, où aucun popup ne peut s'ouvrir, ils donnent leur contenu à la place, et
la ligne continue : les marques de chaque mode (celles d'un client avec son nom
dans `client`), chaque trigger avec ses compteurs, son dernier déclenchement et
d'où il vient, les notifications affichées, les clients connectés de
l'[API](api.md#the-clients-popup), les profils du dossier avec leur description
et s'ils sont activés et posés.

`help` donne les touches par endroit où elles marchent, comme les onglets de
l'aide : `prefix`, `direct`, `copy-mode`, `search`, `line-mode`, `terminal-mode`
et `popups`. Chaque touche a son écriture telle que vous la tapez (`Ctrl-a h`,
avec le préfixe pour celles qui en ont un), le `name` de l'action ou de la
commande nommée qu'elle lance, et son `help`. Un script peut donc vous dire
quelle touche fait quoi avec votre propre `keymap.toml`.

`sessions [filter]...` donne les sauvegardes de session, les plus anciennes
d'abord, limitées par les filtres de `search-sessions` : `device:`, `since:`,
`until:` et `in:`. Chacune a son `stem` (le nom du dossier, ce que prend
`replay-at`), son `name` si vous lui en avez donné un, son `device`, son `start`
et son `end` sous forme de [dates](protocol.md#times) si elles sont connues, sa
`size` en octets, `running` tant qu'elle enregistre encore, et le `day`, la
`week` et le `month` où elle a commencé, en heure locale comme les groupe la
liste des sessions (`2026-12-01`, `2026-W49`, `2026-12`) :

```text
sessions device:ttyUSB0 since:2026-W48
```

`directory` donne les liens enregistrés, les ports série, les ports virtuels et
les ponts TCP avec leur état, voir [le répertoire](directory.md#for-a-script).

#### L'écran {#the-screen}

`screen` lit l'écran en direct, même quand vous êtes remonté dans l'historique.
`screen colors` garde les couleurs en séquences d'échappement ; le popup les
montre comme `␛[1m`, et une copie garde les vraies.

### Recherche, sélection et captures d'écran {#search-selection-and-screenshots}

| Commande | Effet |
| --- | --- |
| `search <text>` | Lance une recherche du texte vers l'avant en mode copie, avec la barre ouverte |
| `scroll-to <line>` | Centre la vue sur une ligne par son numéro, comme un saut à une marque : le numéro de `history-since` en mode ligne, celui de `rows-since` en mode terminal. En mode copie, le curseur y va. Une ligne qui n'est plus gardée est refusée. |
| `select <from> <to>` | Entre en mode copie avec une sélection, pour montrer quelque chose à l'écran, et l'amène dans la vue. Une position est un numéro de ligne (toute la ligne) ou `line:col` : `select 120 125`, `select 120:4 121:10`. |
| `select-clear` | Quitte le mode copie, et sa sélection disparaît. Ne fait rien hors du mode copie. |
| `screenshot <name>` | Enregistre tout de suite le terminal, sans le dialogue. En mode terminal seulement. |

Un nom de capture sans dossier est enregistré dans `screenshot.dir`. Un nom en
`.ans` garde les couleurs ; tout autre est du texte, et `.txt` est ajouté à un
nom sans extension. Voir [Recherche](search.md) et [Captures
d'écran](capture.md#screenshots).

`scroll-to` et `select` numérotent les lignes comme `history-since` en mode
ligne et `rows-since` en mode terminal. En mode terminal, les rangées de l'écran
suivent celles du scrollback : sa rangée du haut est le `newest` de
`rows-since`, donc l'écran peut être sélectionné aussi. Les colonnes commencent
à 0, en caractères en mode ligne et en cellules en mode terminal ; une colonne
au-delà de la fin de sa ligne s'arrête à sa fin. `select` prend la place du mode
copie et d'une sélection que vous étiez en train de faire ; Esc en sort comme
d'habitude. Aucune des deux ne marche sur l'alternate screen.

#### Ce que montre `select` {#what-select-shows}

`select` amène la vue sur sa sélection, même si elle est déjà à l'écran : le
milieu de la sélection va sur la rangée du milieu de la vue. Une sélection plus
haute que la vue commence plutôt sur sa rangée du haut.

Elle dit ensuite ce qu'elle a sélectionné, avec les extrémités comme `select`
les prend et les caractères qu'une copie prendrait, sauts de ligne compris :
`Selected 120:4 to 121:10, 40 chars`. Une colonne au-delà de la fin de sa ligne
est signalée :
`Selected 19:3 to 19:6, 4 chars (col 99 past the line end, cut to 6)`.

`selection` lit la sélection à tout moment, qu'elle vienne de `select`, des
touches ou de la souris :

| Champ | Contenu |
| --- | --- |
| `mode` | `line` ou `terminal`, le mode affiché |
| `line_wise` | `true` quand elle prend des lignes entières |
| `from`, `to` | Ses extrémités, comme `select` les prend : `120` pour une ligne entière, `120:4` sinon |
| `cut` | `true` quand le texte a été coupé après ses 500 premières lignes |
| `text` | Ce qu'une copie prendrait |

Hors du mode copie, en mode copie sans sélection, et sur le panneau des octets
bruts, elle affiche `none`.

### Attendre et arrêter {#waiting-and-stopping}

| Commande | Effet |
| --- | --- |
| `sleep <ms>` | Le reste de la ligne attend ce temps, jusqu'à une minute. L'écran reste en direct. |
| `cancel` | Arrête le fichier en cours d'envoi et un `mash`, et abandonne les commandes en attente. Dans la ligne d'un trigger, seulement celles de ce trigger. |
| `disconnect-clients` | Déconnecte tous les programmes connectés à l'[API](settings.md#api) : leurs commandes sont arrêtées et leurs connexions fermées. L'API continue d'écouter, donc un programme peut se reconnecter. Pas de touche par défaut. |

Vos lignes s'exécutent l'une après l'autre : une ligne lancée pendant qu'une
autre attend s'exécute après elle. Une ligne qui commence par `cancel` est
l'exception : elle s'exécute tout de suite, donc `cancel; send x` n'attend pas.

Une commande qui prend du temps retient le reste de sa ligne jusqu'à sa fin :
`sleep`, `break`, `open` (jusqu'à l'ouverture du lien), `mash` et `wait-for`
(jusqu'à l'arrivée de leur texte) et les transferts de fichiers, `send-file`,
`upload` et `download` (jusqu'à ce que le fichier soit passé).

La ligne d'un [trigger](triggers.md) et celle d'un [profil](profiles.md)
s'exécutent à côté des vôtres, pas derrière elles. Pendant que votre ligne
attend une de ces commandes, la leur continue, et inversement. Une commande qui
échoue n'arrête que le reste de sa propre ligne.

### Attendre un prompt : `mash` {#waiting-for-a-prompt-mash}

```text
mash <text> <until> [every-ms] [timeout-ms]
```

`mash` envoie le texte tout de suite, puis à nouveau toutes les 50 ms (par
défaut) jusqu'à ce que `until` arrive, pendant 15 secondes au plus. C'est fait
pour les bootloaders qui n'écoutent qu'un instant après un reset.

Le reste de la ligne attend `until` :

```text
mash ' ' '=> '; send "printenv\r"
```

Le timeout, une touche tapée pour l'appareil, `cancel`, un détachement ou un
lien perdu l'arrêtent, et abandonnent le reste de la ligne.

Pendant ce temps, la barre d'état affiche `⟳ mash` ; un clic l'arrête.

Avec un reset d'abord, sur une seule touche :

```text
dtr off; rts on; rts off; mash ' ' '=> '
```

### Attendre l'appareil : `wait-for` {#waiting-for-the-device-wait-for}

```text
wait-for <text>...
wait-for-ms <ms> <text>...
wait-for-since <offset> <ms> <text>...
```

`wait-for` retient le reste de la ligne jusqu'à l'arrivée d'un des textes,
pendant 10 secondes au plus ; `wait-for-ms` règle cette durée, jusqu'à 10
minutes. Seul ce qui arrive après son début compte, et un texte coupé entre deux
lectures est quand même trouvé. Les textes acceptent les mêmes échappements que
`send`.

```text
send "flash\r"; wait-for OK ERROR; send "reset\r"
```

Une notification dit quel texte est arrivé. Le timeout, `cancel`, un lien perdu
ou un replay qui démarre abandonnent le reste de la ligne. À la différence de
`mash`, elle n'envoie rien : elle ne fait qu'attendre.

`wait-for-since` compte aussi les octets reçus à partir d'une position, celles
que donnent `raw` et `raw-since`. Elle cherche d'abord dans les octets gardés
depuis, et se termine tout de suite si un texte y est ; sinon, elle attend comme
`wait-for-ms`. C'est utile pour un script qui redémarre une carte, puis attend
son boot : il lit le `newest` de `raw 0 1` avant le reset, et la première ligne
du boot ne peut donc pas se glisser entre le reset et l'attente.

```text
board-reset; wait-for-since 18240 5000 "rst:"
```

Si les octets à partir de cette position ont déjà disparu, au-delà des octets
gardés, la recherche commence au plus ancien encore gardé, et un message le dit.

### Triggers {#triggers}

`trigger on|off|toggle [name]` arme, désarme ou inverse tous les triggers, ou
celui nommé. `trigger reset [name]` remet leurs compteurs à zéro. Les noms se
complètent. Voir [Triggers](triggers.md).

`trigger add <name> <match> <run> [options]` ajoute un trigger jusqu'à ce que
vous quittiez, et `trigger remove <name>` le retire. Voir [Ajouter des triggers
pendant l'exécution](triggers.md#adding-triggers-at-runtime).

### Courbes {#plots}

| Commande | Effet |
| --- | --- |
| `plot <name>` | Montre cette courbe. Les noms se complètent. |
| `plot off` | La cache |
| `plot` | Montre la courbe suivante, rien après la dernière |
| `plot-freeze` | Fige le graphique, ou le rend au direct |
| `plots` | Montre les courbes de `plots.toml`, celle affichée, et la dernière valeur de chacune de ses séries |

Voir [Courbes](plots.md).

### Profils {#profiles}

| Commande | Effet |
| --- | --- |
| `profile load <name>` | Pose le profil par-dessus la configuration, après ceux du lien. Ne fait rien s'il est déjà posé. Les noms se complètent. |
| `profile unload <name>` | Le retire. Ne fait rien s'il n'est pas posé. |
| `profile` | Dit quels profils sont posés |

Un profil chargé ainsi dure jusqu'au changement de lien : il n'est pas
enregistré dans `links.toml`. La sauvegarde de la session s'en souvient, donc
son replay le pose aussi. Voir [Profils](profiles.md).

### Notifications {#notifications}

| Commande | Effet |
| --- | --- |
| `notify <info\|success\|warn\|error> <text>` | Affiche une notification à vous : `notify warn "power-cycle the board"` |
| `notifications` | Ouvre les notifications affichées jusqu'ici, pour en relire une |

Elle suit les règles de celles de maxicom : voir
[Notifications](notifications.md). Elle n'envoie rien à l'appareil : un
[trigger](triggers.md) ou une [commande nommée](keybindings.md#named-commands)
peut donc s'en servir pour vous prévenir, par exemple d'un boot raté.

### Programmes de l'API {#api-programs}

Deux commandes sont faites pour les programmes de l'[API](api.md) : lancées par
vous ou un trigger, elles donnent un avertissement.

| Commande | Effet |
| --- | --- |
| `busy on` | Montre le programme occupé entre ses appels |
| `busy off [level] [outcome]` | Dit qu'il a fini, avec le résultat dans la notification du programme : `busy off warn "2/3 panics recovered"` |
| `narrate <text>` | Montre ce que fait le programme dans un popup en haut de la vue : `narrate "memory test 2/3"` |
| `narrate off` | Enlève le popup |

Voir [Travailler sur la carte](api.md#working-on-the-board) et
[Narration](api.md#narration).

### Marques {#marks}

| Commande | Effet |
| --- | --- |
| `mark [letter]` | Marque la ligne que vous regardez ; sans lettre, l'attend comme prochaine touche |
| `jump-mark [letter]` | Saute à une marque ; sans lettre, l'attend |
| `delete-mark <letter>` | Retire une marque |

Voir [Marques](marks.md).

### Commentaires {#comments}

| Commande | Effet |
| --- | --- |
| `comment <text>` | Met un commentaire sous la dernière ligne reçue : `comment "reset here"` |
| `comment-at <line> <text>` | Met un commentaire sous une ligne, par son numéro |
| `comment-row <row> <text>` | Met un commentaire sous une rangée du terminal, par le numéro que `rows` lui donne |
| `comments show\|hide\|collapse\|expand\|toggle\|clear` | Montre, cache, replie, déplie ou supprime tous les commentaires |

`\n` commence une nouvelle ligne dans un commentaire. Voir
[Commentaires](comments.md).

### Les commandes impossibles sur le lien {#commands-the-link-cant-run}

Une commande que le lien ne peut pas faire, comme tout ce qui envoie pendant un
replay, arrête la ligne à cet endroit et affiche l'erreur.

## Lancer une ligne avec une touche {#running-a-line-from-a-key}

Une touche ne prend pas une ligne de commande : donnez un nom à la ligne dans
`[commands]` de `keymap.toml`, puis mettez ce nom sur la touche. Le nom marche
aussi sur la ligne de commande.

Par exemple, pour mettre une carte dans son bootloader avec une touche, et
envoyer l'octet Ctrl-c avec une autre :

```toml
[prefixed]
F6 = "bootloader"

[direct]
F5 = "ctrl-c"

[commands]
bootloader = { run = "dtr off; rts on; sleep 100; dtr on; rts off; sleep 50; dtr off", help = "Into the bootloader" }
ctrl-c = { run = "send-hex 03", help = "Send Ctrl-c" }
```

La touche lance sa ligne comme si vous l'aviez tapée :

- elle passe après une de vos lignes encore en attente, sauf si elle commence
  par `cancel` ;
- elle ne va pas dans l'historique.

Les touches qui acceptent une commande nommée, et les règles pour un nom, sont
dans [Commandes nommées](keybindings.md#named-commands).

### Les touches par défaut qui lancent une commande {#the-default-keys-running-a-command}

| Touche | Lance | Effet |
| --- | --- | --- |
| `Ctrl-a f` | `break` | Envoie un break |
| `Ctrl-a g` | `plot` | Montre la courbe suivante |
| `Ctrl-a h` | `board-reset` : `dtr off; sleep 100; dtr on` | Donne une impulsion sur DTR, ce qui redémarre la plupart des cartes |
| `Ctrl-a L` | `replay-stop` | Quitte un replay et revient au lien en direct |
| `Ctrl-a U` | `u-boot-toggle` : `trigger toggle u-boot` | Active ou désactive le trigger `u-boot` |
| `Ctrl-a ,` | `mark` | Marque une ligne, en attendant sa lettre |

`,` en mode copie est l'action `mark` propre au mode copie : elle marque tout de
suite la ligne du curseur.

L'onglet Commands de l'aide liste toutes les commandes, et les commandes nommées
avec la ligne que chacune lance.

## Aspect {#look}

`layout`, dans `[command_line]`, dit où s'affiche le prompt :

- `"popup"` (par défaut) : un popup d'une rangée, au tiers de la hauteur de la
  fenêtre, pour que lui et sa liste de complétion soient ensemble au milieu ;
- `"status_bar"` : par-dessus la barre d'état, ou dans le popup quand la barre
  d'état est cachée.

Ses couleurs sont dans `[command_line]` de `theme.toml` : `border` (celle du
popup et de la liste), `prompt` (le `:`), `text`, et `selected` (la complétion
choisie dans la liste).
