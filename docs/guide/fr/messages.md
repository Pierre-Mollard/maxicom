# Messages {#messages}

Cette page liste les avertissements et les erreurs de maxicom, ce que chacun
veut dire, et quoi faire. Cherchez-y les mots d'un message que vous avez reçu.
Une partie entre `<angle brackets>` est remplie par maxicom : un port, un
fichier, une raison.

Les messages apparaissent à trois endroits :

- **dans le shell**, quand maxicom s'arrête avant d'ouvrir son écran ;
- **dans un popup**, pour un échec que vous devez voir ;
- **dans une [notification](notifications.md)**, en haut à droite. Elles restent
  le temps de les lire, les erreurs au moins 6 secondes, voir [Combien de temps
  elles restent](notifications.md#how-long-they-stay).

Un réglage changé dit aussi son nouvel état dans une notification, comme
`Add CR On` ou `Display Mode is Hex`. Ceux-là ne sont pas listés ici.

## Au démarrage, dans le shell {#at-startup-on-the-shell}

maxicom les affiche et s'arrête.

| Message | Signification | À faire |
| --- | --- | --- |
| `Argument error: Unknown argument '<arg>'.` | Une option que maxicom ne connaît pas | `maxicom --help` les liste |
| `Argument error: Missing value for option '<option>'.` | Une option qui attend une valeur était la dernière | Donnez sa valeur : `-b 115200` |
| `Argument error: Invalid baud rate '<value>'`, `Invalid delay '<value>'` | Une valeur qui n'est pas un nombre | |
| `maxicom: could not open the device: <reason>` | Le port donné existe mais ne s'ouvre pas | Voir [Ouvrir un lien](#opening-a-link) plus bas |
| `maxicom: could not open replay file <path>: not a recording (a .raw, its .meta or its folder)` | Le chemin de `--replay` est un `.log` ou un autre fichier | Donnez le dossier de l'enregistrement, son `.raw` ou son `.meta`. Voir [Replay](capture.md#replay). |
| `maxicom: could not open replay file <path>: <reason>` | Le fichier ne s'ouvre pas | La raison vient du système |
| `maxicom: invalid settings syntax in '<file>': …`, `invalid theme in …`, `invalid keybinding in …`, `invalid trigger in …`, `invalid plot in …` | Un fichier de configuration ne se charge pas. Le message nomme le fichier, et la ligne ou la cause. | Corrigez-le. Voir [Réglages](settings.md#errors). |
| `maxicom: no cache folder on this system` | `--cache-dir` n'a pas trouvé de dossier de cache | |
| `maxicom: --headless needs a device: …` | `--headless` sans appareil donné ni dans `[link]` | Donnez-en un : `maxicom --headless -D <device>`. Voir [Headless](headless.md#starting-it). |
| `maxicom: --headless needs the API: …` | L'API n'a pas démarré, la raison est sur la ligne d'avant | Voir [Où elle écoute](api.md#where-it-listens) |

Un port qui n'existe pas au démarrage n'arrête pas maxicom : il l'attend,
derrière un popup « Connection Lost ».

maxicom affiche celui-ci en quittant :

| Message | Signification | À faire |
| --- | --- | --- |
| `maxicom: the disk didn't answer for 5 s: the end of the session backup or recording isn't written` | maxicom a attendu 5 secondes les fichiers de capture, le disque n'a pas répondu (un lecteur réseau dont le serveur a disparu) | Voir [Sur un lecteur réseau](troubleshooting.md#on-a-network-drive) |

## Ouvrir un lien {#opening-a-link}

Ils apparaissent dans une notification, dans la colonne de test du
[répertoire](directory.md), ou dans le shell au démarrage.

| Message | Signification | À faire |
| --- | --- | --- |
| `permission denied opening serial port '<port>'` | Votre utilisateur ne peut pas ouvrir le port | Sous Linux, rejoignez le groupe `dialout` (`uucp` sur Arch). Voir [Dépannage](troubleshooting.md#permission-denied-linux). |
| `serial port '<port>' is held by <holder>` | Un autre programme a le port | Fermez-le, ou détachez-y le port. Voir [Verrous des ports](locks.md#when-a-port-is-already-held). |
| `serial port '<port>' is busy (already in use by another application)` | Le système a refusé le port comme occupé, sans nommer qui le tient | Cherchez le programme qui l'a ouvert |
| `failed to open serial port '<port>' at <baud> baud: <reason>` | Tout autre échec d'ouverture | La raison vient du système |
| `could not connect to '<address>': <reason>` | Une machine TCP a refusé, ou est injoignable | Vérifiez la machine et le port. Voir [Liens TCP](tcp-links.md). |
| `<label> is open in <holder> too` | Un lien TCP qu'un autre maxicom a aussi ouvert (simple avertissement) | Rien, si le serveur accepte plusieurs clients |
| `the server refuses RFC 2217: no line settings` | Un serveur `rfc2217://` qui ne parle pas RFC 2217, comme un simple port telnet | Utilisez `telnet://`, ou activez RFC 2217 sur le serveur. Voir [Liens TCP](tcp-links.md#line-settings-on-an-rfc-2217-link). |
| `Failed to reattach: <reason>` | `Ctrl-a D` n'a pas pu rouvrir le port ; le lien reste détaché | Libérez le port, puis `Ctrl-a D` à nouveau |

## Pendant qu'un lien tourne {#while-a-link-runs}

| Message | Signification | À faire |
| --- | --- | --- |
| `Serial port lost`, `TCP connection lost` | L'appareil a disparu ; le popup Connection Lost s'affiche | Rien : il se rouvre au retour de l'appareil |
| `Serial port detached` | `Ctrl-a D` l'a fermé | `Ctrl-a D` le rouvre |
| `Device idle for <n>s: port detached` | Rien n'est arrivé pendant `inactivity_detach_timeout` | `Ctrl-a D`. Voir [Liens inactifs](links.md#idle-links). |
| `Serial port read error` | La lecture a échoué ; le lien est considéré comme perdu | |
| `break: <reason>` | Le port a refusé le break | |
| `The port is detached: it opens with these settings` | De nouveaux réglages de ligne pendant que le port est détaché ; ils s'appliquent quand vous rattachez | |
| `the server set <value>, asked <value>` | Un serveur RFC 2217 a répondu à un réglage ou à une ligne de contrôle avec une autre valeur que celle demandée | Choisissez une valeur que le port distant accepte |
| Popup « Serial Conf Rejected » | Le driver a refusé les nouveaux réglages de ligne, et le port a gardé les anciens. Les détails nomment les champs. | Choisissez des réglages que l'adaptateur accepte |
| `A file transfer is running: cancel stops it` | Une touche tapée pendant un `upload`, à qui appartient le lien ; dit une fois par upload | Attendez la fin, ou `cancel`. Voir [Pendant l'envoi](file-transfers.md#while-it-runs). |

## Commandes {#commands}

Une commande qui échoue dit pourquoi, précédé de son nom, et abandonne le reste
de sa ligne : `(<n> more not run)` dit combien de commandes ont été abandonnées.
Voir [Ligne de commande](command-line.md).

| Message | Signification |
| --- | --- |
| `unknown command '<name>'` | Aucune commande ne porte ce nom. Tab complète les noms. |
| `<command>: missing argument <name>` | Il manque un argument |
| `<command> takes no argument`, `takes <n> argument(s) at most` | Trop d'arguments |
| `<command>: bad argument <n>: <reason>` | Un argument illisible, comme `'x' is not on/true/1 or off/false/0` ou `odd number of hex digits` |
| `unclosed quote`, `bad escape '<text>'` | C'est la ligne elle-même qui est illisible. Voir [Écrire les arguments](command-line.md#writing-arguments). |
| `a replay has no link to send to` | Une commande qui envoie, pendant un replay |
| `the port isn't open (detached or reconnecting)` | Une commande qui a besoin du port ouvert |
| `a TCP link has no <settings>, its bridge sets them` | `baud`, `dtr`, `break` et les autres sur un lien TCP raw ou telnet |
| `hardware flow control drives RTS (flow none first)` | `rts` avec `flow rtscts` |
| `a file is being sent already (cancel stops it)` | Un second `send-file`, `upload` ou `download` |
| `<path> isn't a folder: YMODEM files come with their names` | `download ymodem` avec le chemin d'un fichier. Voir [Où vont les fichiers](file-transfers.md#where-the-files-go). |
| `a file transfer is running (cancel stops it)` | `send`, `send-hex`, `send-line` ou `mash` pendant un `upload` ou un `download`. Voir [Pendant l'envoi](file-transfers.md#while-it-runs). |
| `a mash runs (cancel stops it)` | `upload` ou `download` pendant qu'un `mash` tourne |
| `Stopped receiving <file>, kept as <part>: <why>` | Un download s'est arrêté au milieu d'un fichier, dont la partie reçue est gardée. Voir [Quand un download échoue](file-transfers.md#when-a-download-fails). |
| `a mash runs already (cancel stops it)` | Un second `mash` |
| `mash: '<text>' didn't come in` | Le mash a dépassé son temps |
| `Mash stopped: <why>` | Une touche a été tapée, le lien s'est fermé, ou un replay a démarré |
| `wait-for: '<text>' didn't come in` | Aucun des textes de `wait-for` n'est arrivé à temps |
| `wait-for: <why> before '<text>' came in` | Le lien s'est fermé, ou un replay a démarré, pendant que `wait-for` attendait |
| `Stopped sending <file> at <n>%: <why>` | L'écriture a échoué, le lien s'est fermé, un replay a démarré, ou un upload a échoué. Voir [Quand un upload échoue](file-transfers.md#when-an-upload-fails). |
| `Cancelled: <file> at <n>%`, `Cancelled: <file>, kept as <part>` | Votre `cancel` a arrêté un transfert ; un download garde son fichier partiel. Voir [Arrêter un transfert](file-transfers.md#stopping-a-transfer). |
| `no trigger named '<name>'`, `triggers.toml has no trigger` | `trigger` ne nomme aucun trigger. Voir [Triggers](triggers.md). |
| `no plot named '<name>'`, `plots.toml has no plot` | `plot` ne nomme aucune courbe, ou le fichier n'en a pas. Voir [Courbes](plots.md). |
| `No plot shown` | `plot-freeze` sans courbe affichée |
| `screenshots are in terminal mode` | `screenshot` en mode ligne |
| `no replay runs`, `the replay isn't paused`, `the replay is finished …` | Une commande de replay qui n'a rien sur quoi agir |
| `a replay can't open a link (replay-stop ends it)` | `open` pendant un replay |
| `line <n> isn't there: <first> to <last>` | `scroll-to` ou `select` sur une ligne que l'historique a supprimée, ou pas encore arrivée |
| `'<text>' is not line or line:col` | Une position de `select` illisible |
| `the alternate screen has no scrollback` | `scroll-to` ou `select` pendant qu'un programme plein écran tourne en mode terminal |
| `attach: a replay has no link`, `detach: a replay has no link` | `attach` ou `detach` pendant un replay |
| `attach: no device picked yet`, `detach: no device picked yet` | `attach` ou `detach` avant le choix d'un port dans le répertoire |

## Fichiers de configuration {#config-files}

| Message | Signification | À faire |
| --- | --- | --- |
| Popup « Config Reload Failed » | Un fichier ne se charge pas ; la configuration en cours reste. Les détails nomment le fichier et la ligne. | Corrigez-le, puis rechargez |
| `Config reloaded; restart to apply: <settings>` | Ces réglages ne sont lus qu'au démarrage | Redémarrez maxicom. Voir [Recharger](settings.md#reload). |
| `Keymap: unreachable <keys>` | Des touches de `[line_mode]` ou `[terminal_mode]` que le préfixe ou `[direct]` prennent avant | Mettez-les sur d'autres touches. Voir [Raccourcis clavier](keybindings.md#sections). |
| `Unknown keys in <file>: <keys>` | Des clés de `config.toml`, `theme.toml` ou `plots.toml` que l'application ne lit pas, comme une faute de frappe : chacune prend sa valeur par défaut | Corrigez-les ou supprimez-les, voir [Clés inconnues](settings.md#unknown-keys) |
| `invalid link in '<file>': link #<n> '<name>': <problem>`, `invalid syntax in '<file>'` | `links.toml` ne se charge pas ; maxicom tourne sans liens enregistrés | Corrigez le fichier. Voir [Liens enregistrés](saved-links.md). |
| `changed in the file meanwhile: not saved` | `links.toml` a changé depuis que le répertoire l'a lu | Rouvrez le répertoire et recommencez |
| `No plot named '<name>' in plots.toml: plot off` | `--plot` ou `plot` dans `config.toml` ne nomme aucune courbe du fichier | Corrigez le nom. Voir [Courbes](plots.md#showing-a-plot). |
| `Plot <name> is gone from plots.toml: plot off` | Un rechargement a retiré la courbe affichée | Choisissez-en une autre avec `Ctrl-a g` |

## Enregistrements et sessions {#recordings-and-sessions}

| Message | Signification | À faire |
| --- | --- | --- |
| Popup « Capture Failed » | Le fichier ou le dossier de l'enregistrement ne peut pas être créé | Vérifiez le chemin et ses droits |
| `recording <stream> already (record-stop stops it)` | `record-start` pendant un enregistrement | `record-stop` d'abord |
| `Full recording stopped: the device changed` | Un autre port, d'autres réglages de ligne, un autre encodage, ou un replay | Lancez un nouvel enregistrement. Voir [Enregistrements complets](capture.md#full-recordings). |
| `Session backup off: <reason>` | Cette session n'est pas sauvegardée, en général parce que le dossier de cache ne peut pas être écrit | Vérifiez le dossier : `maxicom --cache-dir` |
| `Session not restored: too much data came in while asking` | Plus de 4 Mio sont arrivés pendant que la question de restauration était affichée | Voir [La question](capture.md#the-question) |
| `Session not restored: the disk didn't answer` | La dernière session n'a pas été trouvée et lue en 3 secondes ; ce qui est arrivé s'affiche | Voir [Sur un lecteur réseau](troubleshooting.md#on-a-network-drive) |
| `Session not restored: <reason>` | La dernière session n'a pas pu être relue | |
| `The disk doesn't keep up: the captures wait in memory, past 32MB what comes in isn't saved` | La sauvegarde de session et l'enregistrement attendent un disque qui n'a pas répondu pendant 5 secondes, ou plus de 32 Mio attendent | Voir [Sur un lecteur réseau](troubleshooting.md#on-a-network-drive) |
| `The captures are written again`, `The captures are written again: <size> received meanwhile weren't saved` | Le disque répond à nouveau ; ce qui est arrivé au-delà des 32 Mio n'est pas dans les fichiers | |
| `No session folder` | La liste des sessions n'a pas trouvé de dossier de cache | |
| `A running session can't be replayed` | Dans la liste des sessions, sur une session `●` | |
| `Session not deleted: <reason>` | La liste des sessions n'a pas pu supprimer son dossier | |
| `Failed to save screenshot: <reason>` | Le fichier de la capture d'écran ne peut pas être écrit | Vérifiez le chemin |

## L'écran {#the-screen}

| Message | Signification | À faire |
| --- | --- | --- |
| `Terminal window too small (<c>x<r>). Minimum is 30x8` | La fenêtre a moins de 30 colonnes ou de 8 rangées | Agrandissez-la |
| `Raw side panel hidden: …`, `Plot hidden: …` | Il reste moins de 50 colonnes pour un panneau à droite, ou de 12 rangées en bas ; si les deux sont affichés, le panneau des octets bruts disparaît d'abord | Agrandissez la fenêtre, ou rétrécissez l'autre panneau |
| `Line wrap: line mode only` | `Ctrl-a w` en mode terminal, où l'écran revient toujours à la ligne | Voir [Mode terminal](terminal-mode.md#screen-size) |
| `SideView is Off` | Redimensionner le panneau latéral sans panneau des octets bruts ni courbe | `Ctrl-a B` ou `Ctrl-a g` en affiche un |
| `Clipboard error: <reason>` | La copie n'a pas pu être envoyée à votre terminal | Voir [Dépannage](troubleshooting.md#a-copy-doesnt-reach-the-clipboard) |
