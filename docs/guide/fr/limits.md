# Ce que maxicom ne fait pas {#what-maxicom-doesnt-do}

Cette page liste ce que maxicom laisse de côté exprès, ou ne prend pas encore en
charge, avec ce que vous pouvez utiliser à la place. Si une fonction n'est pas
dans ce guide, c'est très probablement qu'elle n'existe pas ; regardez ici avant
de chercher un réglage caché.

## Il n'agit jamais tout seul {#it-never-acts-on-its-own}

### Il ne tape jamais dans l'appareil {#it-never-types-into-the-device}

maxicom n'envoie que ce que vous tapez, mettez sur une touche, ou armez comme
trigger. Il n'envoie jamais une commande de lui-même, même pas pour corriger la
taille du terminal : c'est l'appareil qui lance `resize` et la demande. Voir
[Shells série](terminal-mode.md#serial-shells).

La seule exception est de répondre aux questions qu'un programme de l'appareil
pose à son terminal, comme « où est le curseur ? » ou « quelle est ta
taille ? ». Un programme ne voit pas son terminal, donc il écrit une requête et
attend la réponse : c'est ainsi que `resize` apprend la taille. maxicom répond à
ces requêtes par défaut (tous les groupes de `answer_groups`, dans
`[terminal_mode]`), seulement en direct et en mode terminal.

Un programme peut aussi demander à recevoir la taille à chaque changement, et
maxicom l'envoie alors à chaque redimensionnement : voir [Rapports de taille
demandés par les programmes](terminal-mode.md#size-reports-from-programs). C'est
encore une réponse, à un programme qui l'a demandée, pas une commande tapée dans
l'appareil.

Vous pouvez désactiver les réponses, toutes ou par groupe. Voir [Répondre aux
requêtes de l'appareil](terminal-mode.md#answering-the-devices-queries).

### Il ne lance jamais un autre programme {#it-never-starts-another-program}

Il n'y a ni accès au shell, ni éditeur externe, ni programme d'aide pour les
transferts de fichiers, ni commande lancée sur un événement. XMODEM et YMODEM
sont intégrés. Pour utiliser un autre programme sur le port, détachez d'abord le
lien (`Ctrl-a D`), voir [Détacher et rattacher](links.md#detach-and-attach).

### Il ne réessaie pas un rattachement raté {#it-doesnt-retry-a-failed-reattach}

Quand `Ctrl-a D` n'arrive pas à rouvrir le port, le lien reste détaché jusqu'à
ce que vous réessayiez. Un port débranché, ou une machine TCP arrêtée, est un
cas différent : maxicom les rouvre tout seul.

## Liens {#links}

### Un lien par fenêtre {#one-link-per-window}

Un maxicom montre un lien à la fois, sans onglets ni vues partagées. Pour suivre
deux appareils, lancez deux maxicom. Ils ne peuvent pas ouvrir le même port :
voir [Verrous des ports](locks.md).

### Pas de SSH ni de TLS {#no-ssh-or-tls}

maxicom est un terminal série : il n'a donc ni SSH ni TLS intégrés. Pour
atteindre un pont par un lien chiffré, transférez son port avec `ssh -L`. Voir
[À travers un tunnel SSH](tcp-links.md#through-an-ssh-tunnel).

### RFC 2217 : les réglages seulement {#rfc-2217-settings-only}

Un lien `rfc2217://` règle la ligne et les lignes de contrôle du port distant,
mais ne montre pas l'état de ses lignes d'entrée (CTS, DSR, CD, RI) et ignore
les pauses du contrôle de flux du serveur. Un simple lien `telnet://` ne peut
pas envoyer de break.

### Pas de numérotation de modem {#no-modem-dialing}

Le répertoire ouvre des ports et des liens enregistrés. Il ne compose pas de
numéros de téléphone et n'envoie pas de chaînes d'initialisation de modem. Une
[commande nommée](keybindings.md#named-commands) sur une touche peut envoyer
n'importe quelle chaîne, voir [Ligne de commande](command-line.md).

## Envoyer {#sending}

### Pas de ZMODEM ni de Kermit {#no-zmodem-or-kermit}

`upload` et `download` transfèrent des fichiers avec XMODEM, XMODEM-1K ou
YMODEM, ce qui couvre U-Boot, la plupart des bootloaders et `sb` / `sx` de
lrzsz. Il n'y a ni ZMODEM ni Kermit : pour eux, détachez le lien et lancez `sz`,
`rz` ou `kermit` sur le port. Voir [Transferts de
fichiers](file-transfers.md#zmodem-and-kermit).

### Pas de langage de script {#no-scripting-language}

maxicom n'a pas de langage à lui et n'exécute pas de fichiers de script. À la
place :

- les [triggers](triggers.md) répondent à un prompt quand son texte arrive ;
- les [lignes de commande](command-line.md) enchaînent des commandes, avec
  `sleep` et `wait-for` entre elles, et peuvent aller sur une touche ;
- pour des boucles et des conditions, un script à vous pilote maxicom avec son
  [API](api.md), en shell ou en Python : voir [Scripts](scripting.md).

## L'écran {#the-screen}

### Le mode terminal revient toujours à la ligne {#terminal-mode-always-wraps}

L'écran émulé revient à la ligne à sa propre largeur, comme tout terminal.
Désactiver le retour à la ligne n'existe qu'en mode ligne (`Ctrl-a w`). Pour des
lignes plus larges que la vue, élargissez l'écran et déplacez la vue, voir
[Taille de l'écran](terminal-mode.md#screen-size).

Un appareil ne peut pas non plus le désactiver : `ESC [ ? 7 l` (`tput rmam`) ne
fait rien, et le texte au-delà du bord droit continue sur la rangée suivante, là
où un terminal l'écrirait par-dessus la dernière colonne. Un programme qui
demande d'abord (`ESC [ ? 7 $ p`) reçoit « toujours activé » et peut couper ses
lignes lui-même. Peu le font sur un lien série : ni les shells, ni les logs, ni
les programmes plein écran.

### Certains styles de texte ne sont pas affichés {#some-text-styles-arent-shown}

Le texte clignotant, le texte caché (`ESC [ 8 m`) et le texte barré s'affichent
comme du texte simple. Le gras, l'atténué, l'italique, le souligné, l'inversé et
les couleurs s'affichent comme envoyés. Le test d'alignement de vttest
(`ESC # 8`, un écran plein de `E`) ne fait rien.

### Pas d'images {#no-images}

Les graphiques sixel et kitty ne sont pas dessinés. Leurs octets restent
visibles dans le [panneau des octets bruts](raw-side-panel.md) du mode ligne.

### Certains caractères ne sont pas dessinés tels que reçus {#some-characters-arent-drawn-as-received}

maxicom ne peut pas savoir combien de colonnes votre terminal donne à chaque
caractère. Ceux sur lesquels les terminaux ne sont pas d'accord s'affichent
comme un `▯` atténué, les invisibles ne sont pas envoyés, et un terminal avec
d'autres tables de largeurs peut encore décaler une rangée : `Ctrl-a R`
redessine l'écran. La copie et la recherche ont toujours les vrais caractères.
Voir [Caractères affichés autrement](drawn-characters.md).

### La trace des octets perd le texte qu'un programme plein écran déplace {#the-byte-trace-loses-text-a-full-screen-program-moves}

En mode terminal, le panneau des octets bruts montre tous les octets reçus avec
son propre défilement et, en mode copie, [la trace des
octets](raw-side-panel.md#the-byte-trace) montre quels octets ont dessiné quelle
cellule. Elle suit ce qu'un programme écrit, mais pas où il le déplace ensuite :
une zone de défilement, des lignes insérées ou supprimées, ou l'alternate screen
qui défile (vi, `less`, `top`). Ces cellules ne montrent aucun octet, et leurs
octets montrent leur ancienne cellule comme réécrite. Les octets plus anciens
que ceux gardés n'ont pas de cellule non plus.

### Les lignes et les séquences très longues sont coupées {#very-long-lines-and-sequences-are-cut}

Un appareil peut envoyer une ligne qui ne finit jamais, ou une séquence
d'échappement qui ne finit jamais, par erreur (un fichier binaire affiché) ou
exprès. maxicom les coupe, pour que sa mémoire ne grandisse pas sans fin :

| Quoi | Coupé à | Ce que vous voyez |
| --- | --- | --- |
| Une ligne sans fin | 64 Ko | La suite continue sur une nouvelle ligne, en mode ligne et dans les enregistrements texte |
| Une séquence OSC (`ESC ] …`) | 1 Mio | Elle s'arrête là, et le reste est ignoré |

Une ligne coupée ainsi ne l'est qu'à l'écran et dans le texte : le `.raw` de la
sauvegarde de session et un enregistrement complet gardent tous les octets tels
que reçus, et un replay la coupe à nouveau de la même façon. Une ligne qui finit
d'elle-même avant 64 Ko n'est jamais coupée, et un caractère n'est jamais coupé
en deux.

La limite des OSC laisse la place à la plus longue copie qu'un appareil puisse
faire (voir [Copier depuis
l'appareil](terminal-mode.md#copying-from-the-device)) : elle n'arrête donc que
des séquences que maxicom ignorerait de toute façon. Le panneau des octets bruts
et la trace des octets montrent quand même tous les octets de la séquence.

### Certaines requêtes restent sans réponse {#some-queries-stay-unanswered}

Un programme de l'appareil peut poser des questions à son terminal.
Quelques-unes n'ont jamais de réponse :

- **Les couleurs.** maxicom dessine avec les couleurs de votre terminal, donc il
  ne connaît pas leurs valeurs. Des programmes comme vim devinent alors un fond
  clair ou sombre.
- **Le titre de la fenêtre et le presse-papiers**, par sécurité. maxicom montre
  le titre de l'appareil, et peut le laisser copier dans votre presse-papiers,
  mais ne renvoie jamais ni l'un ni l'autre : l'appareil pourrait lire votre
  presse-papiers, ou donner un titre contenant une commande et se la faire
  retaper.
- **Le protocole de clavier kitty** et les autres rapports de touches plus
  riches.

Voir [Répondre aux requêtes de
l'appareil](terminal-mode.md#answering-the-devices-queries).

## Copier {#copying}

### Le presse-papiers passe par votre terminal {#the-clipboard-goes-through-your-terminal}

maxicom copie avec OSC 52, une séquence d'échappement que votre terminal
transforme en écriture dans le presse-papiers. Il ne parle pas lui-même au
presse-papiers du système. Quand une copie n'arrive pas, voir [Une copie
n'arrive pas dans le
presse-papiers](troubleshooting.md#a-copy-doesnt-reach-the-clipboard).

## Marques {#marks}

### Les marques ne sont pas sauvegardées {#marks-arent-saved}

Les [marques](marks.md) durent tant que maxicom tourne. Un redémarrage, ou une
session restaurée, commence sans elles.

## Enregistrements et replays {#recordings-and-replays}

### Un enregistrement texte ne peut pas être rejoué {#a-text-recording-cant-be-replayed}

Un `.log` contient du texte décodé, pas les octets reçus. Seuls un
enregistrement complet ou une sauvegarde de session peuvent être rejoués. Voir
[Capture](capture.md#what-is-what).

### Un replay de groupe contient au plus un million de lignes {#a-group-replay-holds-at-most-a-million-lines}

Le mode ligne charge 1 000 000 de lignes d'un
[groupe](capture.md#replaying-a-group), et le mode terminal seulement ses
`history_size` rangées. Une notification dit ce qui manque. Pour en lire plus,
copiez le chemin du dossier depuis la [liste des
sessions](capture.md#session-browser) et ouvrez les fichiers `.log` avec un
autre outil.

### Un replay n'envoie rien {#a-replay-sends-nothing}

Les commandes qui envoient sont refusées pendant un replay, et les triggers ne
se déclenchent pas. Voir [Replay](capture.md#replay).
