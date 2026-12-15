# Dépannage {#troubleshooting}

Cette page part de ce que vous voyez. Pour chercher les mots exacts d'un
avertissement ou d'une erreur, voir [Messages](messages.md).

## Le port ne s'ouvre pas {#the-port-doesnt-open}

### Permission refusée (Linux) {#permission-denied-linux}

Rejoignez le groupe du port, puis fermez et rouvrez votre session :

```bash
sudo usermod -aG dialout "$USER"     # uucp sur Arch
```

Voir [Installation](install.md#permissions).

### Tenu par un autre programme {#held-by-another-program}

maxicom nomme le programme : `held by picocom (1234)`. Fermez-le. Si c'est un
autre maxicom, détachez-y le port avec `Ctrl-a D`. Voir [Verrous des
ports](locks.md).

Sous Windows, un port ne s'ouvre que dans un seul programme, et maxicom ne peut
pas toujours dire lequel l'a. Fermez d'abord les moniteurs série (IDE Arduino,
PuTTY).

### Le port n'existe pas {#no-such-port}

Le nom dépend de l'adaptateur et du système : `/dev/ttyUSB0`, `/dev/ttyACM0`,
`COM3`, `/dev/cu.usbserial-XXXX`. Ouvrez le [répertoire](directory.md)
(`Ctrl-a d`, ou `maxicom` seul) pour voir les ports listés par le système. Après
avoir branché une carte, `r` refait la liste.

### WSL2 ne voit aucun port {#wsl2-sees-no-port}

Transférez l'adaptateur avec usbipd-win, ou utilisez un pont TCP. Voir
[Installation](install.md#wsl2).

## Le texte est faux {#the-text-is-wrong}

### Des caractères illisibles {#garbage-characters}

Le baud rate ne correspond pas à celui de l'appareil. Essayez les valeurs
courantes (115200, 9600, 921600) avec `Ctrl-a p`, puis vérifiez le framing
(presque toujours 8N1).

### Les lignes descendent en escalier {#lines-go-down-like-stairs}

Chaque ligne commence là où la précédente s'est arrêtée : l'appareil finit ses
lignes avec LF seulement. Activez add CR avec `Ctrl-a u`. Voir [Encodage et fins
de ligne](encoding-and-newlines.md#received-newlines).

### Les lignes s'écrasent les unes les autres {#lines-overwrite-each-other}

L'appareil finit ses lignes avec CR seulement. Activez add LF avec `Ctrl-a a`.

### Des lettres accentuées bizarres ou des carrés {#odd-accented-letters-or-boxes}

L'encodage ne correspond pas. `Ctrl-a O` passe par utf8, ascii, cp437 (vieux
écrans de BIOS et DOS) et latin1. Voir [Encodage et fins de
ligne](encoding-and-newlines.md#text-encoding).

### Des codes d'échappement affichés comme du texte {#escape-codes-shown-as-text}

Vous voyez des choses comme `^[[32m` en mode ligne : le mode d'affichage est
`raw`. `D` dans le popup des réglages ramène à `pretty`.

### Rien ne s'affiche, mais le compteur RX augmente {#nothing-shows-but-the-rx-count-grows}

- Vérifiez le mode : avec `show_partial_rx` désactivé, le mode ligne cache une
  ligne jusqu'à sa fin.
- Vérifiez que vous n'êtes pas remonté : `Shift-End` revient à la sortie en
  direct.

### Rien n'est reçu du tout {#nothing-is-received-at-all}

- Les fils TX et RX sont peut-être inversés.
- La carte attend peut-être le contrôle de flux. `flow = "none"` est la valeur
  par défaut : vérifiez qu'un lien enregistré ou `--flow` n'a pas activé
  RTS/CTS.

## Les touches et l'appareil {#keys-and-the-device}

### La carte redémarre quand maxicom ouvre le port {#the-board-resets-when-maxicom-opens-the-port}

Ouvrir un port active DTR et RTS, ce qui redémarre les cartes avec un circuit
d'auto-reset (ESP32, Arduino). Tous les terminaux le font, et c'est souvent ce
que vous voulez.

### Ce que je tape ne s'affiche pas {#what-i-type-doesnt-show}

L'appareil ne renvoie pas ce qu'il reçoit. Activez local echo avec `Ctrl-a e`,
dans les deux modes.

### L'appareil veut Enter en CR LF {#the-device-wants-enter-as-cr-lf}

En mode ligne, mettez `tx_eol = "crlf"`, ou appuyez sur `N` dans le popup des
réglages. Le mode terminal envoie CR, comme tous les terminaux.

### `Ctrl-a` est déjà pris {#ctrl-a-is-taken}

tmux, screen ou l'appareil lui-même peuvent avoir besoin de `Ctrl-a`. Appuyez
deux fois pour l'envoyer, ou changez `prefix` dans `keymap.toml`
(`prefix = "ctrl-b"`). Voir [Raccourcis clavier](keybindings.md#the-prefix).

### Une touche que j'ai réglée ne marche pas {#a-key-i-bound-doesnt-work}

L'aide (`Ctrl-a z`) montre les touches en cours. Si le fichier ne s'est pas
chargé, maxicom l'a nommé au démarrage, ou dans le popup du rechargement.

### vim ou top se dessine à la mauvaise taille, le shell revient à la ligne au mauvais endroit {#vim-or-top-draws-at-the-wrong-size-the-shell-wraps-at-the-wrong-column}

L'appareil ne connaît pas la taille de la fenêtre. Voir [Shells
série](terminal-mode.md#serial-shells).

## Séquences d'échappement et données binaires {#escape-sequences-and-binary-data}

maxicom lit ce que l'appareil envoie comme un terminal : en plus du texte, il y
a des octets de contrôle et des séquences d'échappement, et certaines sont des
questions auxquelles il
[répond](terminal-mode.md#answering-the-devices-queries). La plupart du temps,
c'est ce que vous voulez. Avec des données binaires, ou un programme qui fait
quelque chose d'inhabituel, ces entrées aident.

### Un programme de l'appareil s'affiche mal {#a-program-on-the-device-doesnt-look-right}

Un écran mal dessiné, une couleur ou un mode qui ne prend pas, un programme qui
semble attendre quelque chose : maxicom ne traite peut-être pas une séquence
qu'il envoie. Listez les groupes à surveiller dans `notify_unhandled`, dans
`[terminal_mode]`, et rechargez avec `Ctrl-a r` :

```toml
notify_unhandled = ["controls", "c1", "escape", "csi", "osc", "strings"]
```

Une notification nomme alors ce qui est arrivé sans être traité, et combien de
fois : `Unhandled: CSI ?2027h ×3, OSC 52`. Relancez le programme et regardez-la.
Les groupes sont expliqués dans [Ce que le terminal ne traite
pas](terminal-mode.md#what-the-terminal-doesnt-handle), et [Ce que maxicom ne
fait pas](limits.md) liste ce qui est laissé de côté exprès. Pour voir à quel
endroit de la sortie, listez les mêmes groupes dans `mark_unhandled` : un
marqueur s'affiche dans chaque cellule où quelque chose n'a pas été traité, voir
[Marqueurs à l'écran](terminal-mode.md#markers-on-the-screen). Remettez les deux
à `[]` quand vous avez fini.

### La notification « Unhandled » ne s'arrête jamais {#the-unhandled-notification-never-stops}

Des nombres comme `NUL ×95526` et une longue liste de types veulent dire que
l'appareil envoie des données binaires, ou que le baud rate est faux et que le
texte arrive illisible (vérifiez-le avec `Ctrl-a p`). La notification a raison,
mais elle ne sert à rien ici : mettez `notify_unhandled = []`, ou ne gardez que
les groupes que vous cherchez.

### La notification montre OSC 7, OSC 133 ou ?2026 à chaque prompt {#the-notification-shows-osc-7-osc-133-or-2026-on-every-prompt}

Ils viennent de votre shell ou de vos programmes, et sont sans danger quand ils
sont ignorés : le dossier en cours, les marques de prompt, le dessin
synchronisé. Ils sont dans le groupe `shell` : retirez-le de `notify_unhandled`.

### La notification ne montre rien {#the-notification-shows-nothing}

- `notify_unhandled` est vide par défaut : rien n'est compté.
- Seul ce que l'appareil envoie compte. Ni une session restaurée, ni ce que
  maxicom écrit lui-même, comme le local echo.
- Ce à quoi maxicom répond ou ce qu'il utilise compte comme traité : les
  requêtes des groupes de `answer_groups`, le titre de l'appareil, ses copies
  dans le presse-papiers.
- En mode ligne, les octets n'atteignent le terminal que si les deux modes sont
  alimentés, ce que fait la valeur par défaut
  `dual_mode_buffering = "always_both"`.

### Des caractères apparaissent tout seuls au prompt de l'appareil {#characters-appear-at-the-devices-prompt-by-themselves}

Quelque chose comme `^[[0n`, `1;1R` ou `^[[?62;22c` s'affiche au prompt, ou une
commande échoue sur une entrée que vous n'avez pas tapée. Ce sont les réponses
de maxicom à des requêtes : un programme a posé une question et s'est arrêté
avant de lire la réponse, ou l'appareil a envoyé des données binaires où
quelques octets se lisent comme une requête.

Appuyez sur `R` dans le popup des réglages (`Ctrl-a o`) pour désactiver les
réponses pendant la session, ou videz `answer_groups` dans `[terminal_mode]`
pour les désactiver pour de bon. Pour garder les plus utiles, ne retirez qu'un
groupe : `status` et `size` répondent aux requêtes de curseur et de taille dont
`resize` a besoin. `enq_answer` est envoyé à chaque octet `0x05` : laissez-le
vide avec des données binaires.

### Avant d'envoyer des données binaires à la main {#before-sending-binary-data-by-hand}

Un fichier envoyé tel quel (`send-file`), ou des octets collés pour un
bootloader qui attend un upload, vont à un appareil qui peut les renvoyer.
maxicom lit alors cet écho comme tout le reste :

- les réponses aux requêtes qu'il y trouve partent vers l'appareil, au milieu de
  vos données : désactivez-les d'abord avec `R` dans le popup des réglages, et
  réactivez-les après ;
- gardez `notify_unhandled` vide, sinon il compte tout le fichier ;
- gardez `device_clipboard` désactivé (par défaut), sinon quelques octets qui se
  lisent comme une copie pourraient remplacer votre presse-papiers.

Un [upload XMODEM ou YMODEM](file-transfers.md#uploading-with-xmodem-or-ymodem)
n'en a pas besoin : les réponses attendent pendant le transfert.

### Un programme attend une seconde avant de démarrer {#a-program-waits-a-second-before-it-starts}

vim, l'éditeur de ligne d'un shell ou `resize` posent une question au terminal
et attendent la réponse, puis abandonnent après un timeout. Avec les réponses
désactivées, ou leur groupe absent de `answer_groups`, ils attendent à chaque
fois. Réactivez-les avec `R` dans le popup des réglages, ou remettez les
groupes.

## La copie et l'écran {#copying-and-the-screen}

### Une copie n'arrive pas dans le presse-papiers {#a-copy-doesnt-reach-the-clipboard}

maxicom copie à travers le terminal (OSC 52). Dans tmux, ajoutez
`set -g set-clipboard on` ; dans les autres terminaux, vérifiez que l'accès au
presse-papiers est autorisé. Voir [Mode copie et
souris](copy-mode-and-mouse.md#where-the-copy-goes).

### Je ne peux pas sélectionner avec la souris de mon terminal {#i-cant-select-with-my-terminals-mouse}

C'est maxicom qui a la souris. Désactivez-la avec `Ctrl-a M`, ou tenez Shift
pendant la sélection, ce qui marche dans la plupart des terminaux.

### Les bordures ou la barre d'état ont disparu {#borders-or-the-status-bar-are-gone}

maxicom démarre sans [bordures](settings.md#borders), à la différence de
certaines captures de ce guide. Si vous les avez activées, ou si c'est la barre
d'état qui a disparu, la fenêtre est plus petite que `hide_borders_below` ou
`hide_status_bar_below`. Voir [Petites fenêtres](settings.md#small-windows).

### Des restes de caractères à l'écran {#leftover-characters-on-the-screen}

Des morceaux d'anciennes lignes restent après un défilement, des caractères
arrivent sur les bordures, ou une rangée est décalée, le plus souvent après des
données binaires. Appuyez sur `Ctrl-a R` pour redessiner tout l'écran. Certains
caractères n'ont pas la même largeur pour votre terminal et pour maxicom, voir
[Caractères affichés autrement](drawn-characters.md).

### Des lignes ou des symboles mal dessinés sous Windows {#lines-or-glyphs-drawn-wrong-on-windows}

Utilisez Windows Terminal.

### L'historique a disparu après un redémarrage {#the-history-is-gone-after-a-restart}

La dernière session ne revient que sur le même appareil avec les mêmes réglages
de ligne, et pendant `restore_max_age` (1 jour par défaut). Voir
[Restauration](capture.md#which-session-comes-back).

## Fichiers de configuration {#config-files}

### maxicom s'arrête au démarrage en nommant un fichier {#maxicom-stops-at-startup-naming-a-file}

Ce fichier est illisible, et le message dit où. Corrigez-le, ou supprimez-le
pour retrouver ses valeurs par défaut.

### Un changement ne s'applique pas {#a-change-doesnt-apply}

`Ctrl-a r` recharge les fichiers. Quelques réglages demandent un redémarrage, et
le rechargement les nomme. Voir [Recharger](settings.md#reload).

### Revenir aux valeurs par défaut {#back-to-the-defaults}

Supprimez le fichier (`keymap.toml`, `theme.toml`...). maxicom le réécrit au
prochain démarrage.

## Sur un lecteur réseau {#on-a-network-drive}

Les sauvegardes de session et la configuration peuvent être sur NFS, SMB ou
sshfs, par exemple avec un dossier personnel en réseau. Un serveur lent ou
surchargé fait attendre chaque accès à un fichier, et un serveur disparu les
fait attendre jusqu'à son retour.

maxicom fait ce travail de fichiers dans des threads : l'écran, les touches et
la lecture de l'appareil n'attendent donc jamais le disque :

- la sauvegarde de session, les enregistrements, leurs notifications et
  commentaires (un avertissement dit quand le disque ne suit pas et, au-delà de
  32 Mio en attente, ce qui arrive n'est pas sauvegardé) ;
- la restauration de la dernière session (abandonnée après 3 secondes), la liste
  des sessions, son aperçu et ses suppressions, un replay de groupe, le
  nettoyage des vieilles sessions ;
- le fichier d'un replay, et ceux de `send-file`, `upload` et `download`.

Quitter attend au plus 5 secondes les fichiers de capture, puis quitte quand
même et le dit dans le shell.

Ce qui attend encore le disque, exprès : les fichiers de configuration au
démarrage et à un rechargement ou un changement d'appareil, la liste des noms
des sessions quand une session commence, et les petites actions que vous lancez
vous-même (nommer une session, enregistrer un lien, une capture d'écran, ouvrir
le fichier d'un enregistrement ou d'un transfert, qui disent tout de suite si
elles échouent). Sur un serveur disparu, elles attendent son retour, comme tout
accès à un fichier dans n'importe quel programme.

### Partager le dossier entre plusieurs machines {#sharing-the-folder-between-machines}

Plusieurs machines peuvent partager un dossier de sessions, avec un dossier
personnel en réseau. Une session en cours est marquée par un verrou sur son
`.raw` : aucun nettoyage ni suppression d'un maxicom ne l'enlève donc. Sur
NFSv4, le verrou vaut entre les machines. Avec `nolock`, `local_lock`, ou un
système de fichiers qui ne partage pas ses verrous, chaque machine ne voit que
les siens. Une session en cours donne donc aussi un signe de vie : sa sauvegarde
touche son `.raw` chaque minute, même quand l'appareil n'envoie rien.

Une session enregistrée par une autre machine compte comme en cours tant que son
`.raw` a changé dans les 10 dernières minutes, quoi que dise le verrou : le
nettoyage la garde, la liste la marque en cours et ne la supprime pas.
Silencieuse plus longtemps (la machine a quitté ou planté), c'est une session
terminée comme une autre. Les sessions de cette machine-ci ne suivent que le
verrou, qui vaut toujours sur une seule machine.
