# Raccourcis clavier {#keybindings}

Toutes les touches de maxicom sont définies dans `keymap.toml`, dans le dossier
de configuration (voir [Réglages](settings.md)).

- L'aide (`Ctrl-a z`) liste les touches en cours, avec vos changements.
- `Ctrl-a r` applique un changement sans quitter.
- Supprimer le fichier ramène les touches par défaut au prochain démarrage.

## Actions et commandes {#actions-and-commands}

Une touche lance une action ou une commande, et les deux ne se comportent pas de
la même façon.

Une **action** est ce que fait une touche dans son mode, et elle a lieu tout de
suite : `toggle-local-echo`, `up` en mode copie, `next` dans la barre de
recherche. Le mode copie, la barre de recherche, le mode ligne, le mode terminal
et les popups ont chacun leurs actions.

Une **commande** est ce que vous tapez sur la [ligne de
commande](command-line.md). Elle peut prendre des arguments, comme `send AT\r`
ou `baud 9600`, et elle attend son tour : elle passe après vos lignes encore en
cours, dans l'ordre, et `cancel` l'arrête.

Les deux se rejoignent à quelques endroits :

- Toute action de `[prefixed]` et `[direct]` est aussi une commande : vous
  pouvez donc la taper sur la ligne de commande. Là, elle attend son tour comme
  une autre commande.
- Une commande qui marche sans argument, comme `break`, `plot` ou `mark`, peut
  aller telle quelle sur une touche. L'aide la liste avec les actions, mais elle
  s'exécute toujours comme une commande : `Ctrl-a f` pendant un `sleep 5000`
  attend sa fin.
- Une [commande nommée](#named-commands) donne un nom à une ligne de commande,
  pour qu'une touche puisse la lancer.

## Le fichier {#the-file}

```toml
prefix = "ctrl-a"

[prefixed]      # après le préfixe : Ctrl-a, puis la touche
d = "directory"
F6 = "bootloader"

[direct]      # sans le préfixe, dans les deux modes
ctrl-q = "quit"

[commands]            # des lignes de commande sous un nom
bootloader = { run = "dtr off; rts on; sleep 100; dtr on; rts off; sleep 50; dtr off", help = "Into the bootloader" }
```

### Le préfixe {#the-prefix}

`prefix` est la touche qui commence les touches de maxicom. Changez-la quand
`Ctrl-a` est déjà pris, par tmux ou screen, ou par un appareil qui en a besoin :

```toml
prefix = "ctrl-b"
```

Appuyer deux fois sur le préfixe envoie la touche elle-même à l'appareil.

Après un déplacement d'un pas, le préfixe reste actif : appuyez à nouveau sur la
touche pour continuer, sans le préfixe. Ce sont les déplacements d'une ligne et
les pans (`scroll-up`, `scroll-down`, `pan-left`, `pan-right`) et tous ceux du
panneau latéral (`scroll-side-*`, `page-side-*`, `pan-side-*`). Toute autre
touche y met fin, et s'exécute comme après le préfixe si elle a une action :
`Esc` y met fin et ne fait rien d'autre. La barre d'état montre le préfixe tant
qu'il est actif.

### Écrire une touche {#writing-a-key}

Une touche s'écrit avec ses modificateurs, reliés par `-` : `ctrl-a`, `alt-r`,
`shift-pageup`, `ctrl-shift-left`.

Les touches qui ont un nom sont `enter`, `esc`, `tab`, `backtab` (Shift-Tab),
`backspace`, `del`, `ins`, `space`, `up`, `down`, `left`, `right`, `pageup`,
`pagedown`, `home`, `end`, et `f1` à `f12`.

Toute autre touche est son caractère : `d`, `/`, `[`. Une majuscule veut dire
cette lettre avec Shift : `D` est donc Shift-d.

Mettez entre guillemets les touches que TOML n'accepte pas seules :
`"/" = "enter-search"`, `"?" = "enter-search-backward"`.

### Ce que fait une touche {#what-a-key-does}

Une valeur est un nom : une action de sa section, parmi les listes plus bas, ou
une [commande nommée](#named-commands). Dans `[prefixed]` et `[direct]`, une
commande qui marche sans argument convient aussi, comme `break` ou `plot` (voir
[Actions](#actions)).

Une ligne de commande ne va pas sur une touche. Donnez-lui un nom dans
`[commands]`, puis mettez ce nom sur la touche :

```toml
[prefixed]
h = "board-reset"

[commands]
board-reset = { run = "dtr off; sleep 100; dtr on", help = "Pulse DTR, which resets most boards" }
```

### Changer une section {#changing-a-section}

Une section que vous écrivez dans le fichier remplace entièrement la section par
défaut. Une section que vous laissez de côté garde ses valeurs par défaut.

Pour ajouter une seule touche à `[prefixed]`, copiez donc toute la section du
fichier par défaut et ajoutez-y votre ligne.

Une section de votre fichier ne reçoit pas non plus les nouvelles touches par
défaut d'une version suivante.
[`maxicom --write-config`](settings.md#updating-the-files) les ajoute.

### Erreurs {#errors}

Une touche ou une action illisible empêche le fichier de se charger, et maxicom
nomme la coupable. Au démarrage, maxicom ne démarre pas ; à un rechargement, les
touches en cours restent.

Une ligne de commande sur une touche est aussi une erreur, et le message dit où
la mettre :

```text
in [prefixed]: h: a command line goes in [commands] under a name, then bind the name
```

## Sections {#sections}

| Section | Quand | Une touche accepte |
| --- | --- | --- |
| `[prefixed]` | Après le préfixe, dans les deux modes | Une [action](#actions), une commande qui marche sans argument, une commande nommée |
| `[direct]` | Sans le préfixe, dans les deux modes : ces touches n'atteignent jamais l'appareil | Pareil |
| `[line_mode]` | En mode ligne, pendant la saisie | Une [action du mode ligne](#line_mode), une commande nommée |
| `[terminal_mode]` | En mode terminal, avant que la touche parte vers l'appareil | Une [action du mode terminal](#terminal_mode), une commande nommée |
| `[copy_mode]` | En mode copie | Une [action du mode copie](#copy_mode), une commande nommée |
| `[search_mode]` | Quand la barre de recherche est ouverte | Seulement une [action de la barre de recherche](#search_mode) |
| `[dialog]` | Dans les popups | Seulement une [action des popups](#dialog) |
| `[commands]` | Pas des touches : les [commandes nommées](#named-commands) que les touches lancent | |

Les sections des modes n'acceptent pas les actions et commandes de `[prefixed]`
et `[direct]` : donnez-leur un nom dans `[commands]` pour les mettre sur une
touche d'un mode. Dans la barre de recherche et les popups, les autres touches
écrivent du texte, donc seules leurs propres actions y vont.

Les touches de `[prefixed]` et `[direct]` ne font rien en mode copie et en
recherche. Une touche de `[direct]` liée à une commande nommée fait exception :
elle marche aussi en mode copie, sauf si une touche de `[copy_mode]` la prend.

La touche pour quitter est l'autre exception, et marche partout. Sur un popup,
champs de texte compris, elle ferme le popup ; ailleurs (mode copie, barre de
recherche), elle demande s'il faut quitter, et un second appui quitte. Appuyer
trois fois sur `Ctrl-q` quitte donc toujours maxicom. Sur les alertes du lien et
la question de restauration, qui ne font pas que se fermer, elle demande tout de
suite. Après le préfixe, `Ctrl-a q` et `Ctrl-a x` font pareil.

Les sections portent le nom des onglets de l'aide. Jusqu'à la 0.1.2,
`[prefixed]`, `[direct]` et `[dialog]` s'appelaient `[prefix_actions]`,
`[direct_actions]` et `[dialog_actions]` : un fichier qui utilise encore ces
noms donne un avertissement, et ses touches ne sont pas lues.

Certains popups ont leurs propres touches en plus de `[dialog]`, comme `n`, `e`
et `s` dans le répertoire. Celles-là sont fixes, et chaque chapitre les liste.

## Commandes nommées {#named-commands}

`[commands]` donne un nom à une ligne de commande. Une touche la lance par ce
nom, et la ligne de commande aussi : tapez-y `board-reset`, et son aide
s'affiche dans la complétion.

```toml
[commands]
board-reset = { run = "dtr off; sleep 100; dtr on", help = "Pulse DTR, which resets most boards" }
ctrl-c = { run = "send-hex 03", help = "Send Ctrl-c, which stops the program running" }
ctrl-d = { run = "send-hex 04", help = "Send Ctrl-d: the end of the input, or a shell's logout" }
u-boot-toggle = { run = "trigger toggle u-boot", help = "Arm / disarm the u-boot trigger" }
```

Ces quatre-là sont celles par défaut. `board-reset` est sur `Ctrl-a h` et
`u-boot-toggle` sur `Ctrl-a U` ; `ctrl-c` et `ctrl-d` n'ont pas de touche,
prêtes à être mises sur une touche ou tapées.

| Clé | |
| --- | --- |
| `run` | La ligne de commande : des commandes enchaînées avec `;`, comme sur la [ligne de commande](command-line.md) |
| `help` | Ce que l'aide et la complétion montrent. Facultatif : sans elle, elles montrent la ligne. |

Une commande nommée s'exécute comme une ligne que vous tapez. Elle attend son
tour derrière vos lignes encore en cours, et elle ne va pas dans l'historique de
la ligne de commande.

L'onglet Commands de l'aide liste les commandes nommées avec la ligne que
chacune lance.

### Mettre une commande nommée sur une touche {#binding-a-named-command}

Une commande nommée va sur une touche de `[prefixed]`, `[direct]`,
`[line_mode]`, `[terminal_mode]` ou `[copy_mode]` :

```toml
[direct]
F5 = "ctrl-c"

[line_mode]
F6 = "ctrl-d"
```

- Une touche de `[line_mode]`, `[terminal_mode]` ou `[copy_mode]` ne la lance
  que dans ce mode.
- Une touche de `[direct]` la lance dans les deux modes, et aussi en mode copie,
  sauf si une touche de `[copy_mode]` prend la même.
- La barre de recherche et les popups n'acceptent pas de commandes nommées : les
  touches y écrivent du texte.

L'aide liste la touche dans l'onglet de sa section, avec l'aide de la commande.

### Ce que peut être une commande nommée {#what-a-named-command-can-be}

Une commande nommée qui ne respecte pas une de ces règles empêche le fichier de
se charger, et maxicom la nomme :

- Son nom est un seul mot : lettres, chiffres, `-` et `_`.
- Aucune commande intégrée ni aucune action ne porte son nom.
- Sa ligne est lisible, et lance quelque chose.
- Elle ne lance que des commandes intégrées, pas une autre commande nommée.
- Elle ne prend pas d'argument : une touche liée à `board-reset 3` est une ligne
  de commande, donc refusée.

À la différence des autres sections, un `[commands]` que vous écrivez ne
remplace pas celui par défaut : les commandes par défaut restent, et une des
vôtres qui porte le même nom prend sa place. Les touches par défaut continuent
donc de marcher quand vous ajoutez vos commandes.

## Touches par défaut {#default-keys}

### `[prefixed]` {#prefixed}

| Touche | Action | |
| --- | --- | --- |
| `Ctrl-a $` | `pan-end` | Pan jusqu'à la fin de la ligne |
| `Ctrl-a '` | `marks` | Ouvrir les marques |
| `Ctrl-a (` / `Ctrl-a )` | `prev-mark` / `next-mark` | Aller à la marque au-dessus / en dessous |
| `Ctrl-a ,` | `mark` | Marquer une ligne, attend sa lettre |
| `Ctrl-a /` | `enter-search` | Chercher dans l'historique |
| `Ctrl-a 0` | `pan-home` | Pan jusqu'au début de la ligne |
| `Ctrl-a :` | `command-line` | Ouvrir la ligne de commande |
| `Ctrl-a <` | `side-grow-5` | Agrandir le panneau latéral de 5 % |
| `Ctrl-a >` | `side-shrink-5` | Rétrécir le panneau latéral de 5 % |
| `Ctrl-a ?` | `enter-search-backward` | Chercher dans l'historique depuis la fin |
| `Ctrl-a B` | `toggle-display-raw` | Changer la vue du panneau des octets bruts |
| `Ctrl-a C` | `clear-history` | Effacer l'historique |
| `Ctrl-a D` | `toggle-attach` | Détacher / rattacher le lien |
| `Ctrl-a E` | `auto-resize-emulator` | Adapter l'émulateur à la vue |
| `Ctrl-a G` | `plot-freeze` | Figer / libérer la courbe |
| `Ctrl-a K` | `screenshot-text` | Capture d'écran du terminal en texte simple |
| `Ctrl-a L` | `replay-stop` | Arrêter le replay et revenir au lien qu'il remplaçait |
| `Ctrl-a M` | `toggle-mouse` | Activer ou non la souris |
| `Ctrl-a N` | `dismiss-notifications` | Fermer toutes les notifications |
| `Ctrl-a O` | `toggle-text-encoding` | Changer l'encodage du texte |
| `Ctrl-a P` | `profiles` | Ouvrir les profils |
| `Ctrl-a R`, `Ctrl-a Ctrl-l` | `redraw` | Redessiner tout l'écran, pour effacer des restes |
| `Ctrl-a T` | `triggers` | Ouvrir les triggers |
| `Ctrl-a U` | `u-boot-toggle` | Une commande nommée : armer / désarmer le trigger `u-boot` |
| `Ctrl-a W` | `resize-dialog` | Régler la taille du terminal |
| `Ctrl-a [`, `Ctrl-a b` | `enter-copy-mode` | Entrer en mode copie |
| `Ctrl-a a` | `toggle-add-lf` | Lire un CR reçu comme CR LF |
| `Ctrl-a c` | `clear` | Effacer la vue, l'historique restant au-dessus |
| `Ctrl-a d` | `directory` | Ouvrir le répertoire : les ports série où aller |
| `Ctrl-a Down` | `scroll-down` | Descendre d'une ligne |
| `Ctrl-a e` | `toggle-local-echo` | Activer ou non local echo |
| `Ctrl-a f` | `break` | Tenir la ligne en break, 250 ms par défaut |
| `Ctrl-a g` | `plot` | Montrer la courbe suivante, rien après la dernière |
| `Ctrl-a h` | `board-reset` | Une commande nommée : impulsion sur DTR, qui redémarre la plupart des cartes |
| `Ctrl-a j` | `sessions` | Ouvrir les sauvegardes de session |
| `Ctrl-a k` | `screenshot-bytes` | Capture d'écran du terminal avec ses couleurs |
| `Ctrl-a l` | `record` | Lancer / arrêter un enregistrement (texte ou complet) |
| `Ctrl-a Left` | `pan-left` | Pan vers la gauche |
| `Ctrl-a m` | `toggle-input-mode` | Passer du mode ligne au mode terminal |
| `Ctrl-a n` | `dismiss-notification` | Fermer la notification du haut |
| `Ctrl-a o`, `Ctrl-a s` | `settings` | Ouvrir les réglages |
| `Ctrl-a p` | `link-settings` | Ouvrir les réglages du lien |
| `Ctrl-a PageDown` | `page-down` | Descendre d'une page |
| `Ctrl-a PageUp` | `page-up` | Monter d'une page |
| `Ctrl-a q`, `Ctrl-a x` | `quit` | Quitter maxicom |
| `Ctrl-a r` | `reload-config` | Recharger les fichiers de configuration |
| `Ctrl-a Right` | `pan-right` | Pan vers la droite |
| `Ctrl-a Shift-Down` | `scroll-side-down` | Descendre le panneau latéral d'une ligne |
| `Ctrl-a Shift-Left` | `pan-side-left` | Pan du panneau latéral vers la gauche |
| `Ctrl-a Shift-PageDown` | `page-side-down` | Descendre le panneau latéral d'une page |
| `Ctrl-a Shift-PageUp` | `page-side-up` | Monter le panneau latéral d'une page |
| `Ctrl-a Shift-Right` | `pan-side-right` | Pan du panneau latéral vers la droite |
| `Ctrl-a Shift-Up` | `scroll-side-up` | Monter le panneau latéral d'une ligne |
| `Ctrl-a t` | `toggle-display-timestamp` | Montrer ou non les timestamps |
| `Ctrl-a u` | `toggle-add-cr` | Lire un LF reçu comme CR LF |
| `Ctrl-a Up` | `scroll-up` | Monter d'une ligne |
| `Ctrl-a w` | `toggle-line-wrap` | Changer le retour à la ligne |
| `Ctrl-a z` | `help` | Ouvrir l'aide |

`Ctrl-a Ctrl-a` envoie `Ctrl-a` à l'appareil.

### `[direct]` {#direct}

| Touche | Action | |
| --- | --- | --- |
| `Ctrl-q` | `quit` | Quitter maxicom |
| `Shift-End` | `scroll-to-bottom` | Aller tout en bas |
| `Shift-Home` | `scroll-to-top` | Aller tout en haut |
| `Shift-PageDown` | `page-down` | Descendre d'une page |
| `Shift-PageUp` | `page-up` | Monter d'une page |

### `[line_mode]` {#line_mode}

| Touche | Action | |
| --- | --- | --- |
| `Enter` | `submit` | Envoyer la ligne |
| `Up`, `Ctrl-p` / `Down`, `Ctrl-n` | `history-prev` / `history-next` | Parcourir les lignes envoyées |
| `Ctrl-u` | `clear-line` | Effacer la saisie |
| `Ctrl-c` | `interrupt` | Envoyer `0x03` |
| `PageUp` / `PageDown` | `page-up` / `page-down` | Faire défiler l'historique |
| `Alt-r` | `auto-resize-remote-line` | Envoyer la largeur de la vue à l'appareil |

Les touches d'édition de la saisie (Ctrl-w, Ctrl-k, Alt-b, les touches vi après
Esc) sont intégrées : voir [Mode ligne](line-mode.md#editing-the-line).

### `[terminal_mode]` {#terminal_mode}

| Touche | Action | |
| --- | --- | --- |
| `Alt-r` | `auto-resize-remote` | Envoyer la taille de l'émulateur à l'appareil |

### `[copy_mode]` {#copy_mode}

| Touche | Action | |
| --- | --- | --- |
| `h` `j` `k` `l`, flèches | `left` `down` `up` `right` | Déplacer le curseur |
| `0` / `$` | `start-of-line` / `end-of-line` | Début / fin de la ligne |
| `v`, `Space` | `select` | Commencer une sélection |
| `V` | `select-line` | Sélectionner des lignes entières |
| `y`, `Enter` | `yank` | Copier et sortir |
| `Y` | `yank-side-inspector` | Copier les octets comme le panneau des octets bruts les montre |
| `Tab` | `toggle-side` | Amener le curseur dans le panneau des octets bruts, et revenir |
| `Ctrl-y` / `Ctrl-e` | `scroll-up` / `scroll-down` | Faire défiler la vue d'une ligne, ou le panneau des octets bruts en mode terminal si le curseur y est |
| `PageUp` / `PageDown` | `page-up` / `page-down` | Une page |
| `,` | `mark` | Marquer la ligne du curseur, attend sa lettre |
| `'` | `marks` | Ouvrir les marques |
| `(` / `)` | `prev-mark` / `next-mark` | Curseur à la marque au-dessus / en dessous |
| `/` / `?` | `search` / `search-backward` | Chercher depuis le curseur, vers l'avant / l'arrière |
| `n` / `N` | `search-next` / `search-prev` | Résultat suivant de la dernière recherche, dans son sens / dans l'autre |
| `*` | `search-word` | Chercher le mot sous le curseur, vers l'avant |
| | `search-word-backward` | Pareil, vers l'arrière (le `#` de vim, pas de touche par défaut) |
| `z` | `toggle-comments` | Replier ou déplier les [commentaires](comments.md) de la ligne du curseur |
| `Z` | `toggle-all-comments` | Replier ou déplier tous les commentaires |
| `q`, `Esc` | `exit` | Sortir |

Les déplacements de vi (`w`, `b`, `gg`, `G`, `iw`...) sont intégrés : voir [Mode
copie et souris](copy-mode-and-mouse.md#copy-mode).

### `[search_mode]` {#search_mode}

| Touche | Action | |
| --- | --- | --- |
| `Ctrl-n` / `Ctrl-p` | `next` / `previous` | Résultat suivant / précédent |
| `Enter` | `confirm` | Fermer la barre, le curseur sur le résultat |
| `Esc` | `cancel` | Fermer la barre, retour au point de départ de la recherche |
| `Tab` | `search-kind` | Texte ou octets |
| `Up` / `Down` | `history-prev` / `history-next` | Parcourir les recherches précédentes |

### `[dialog]` {#dialog}

| Touche | Action | |
| --- | --- | --- |
| `Up` `k` / `Down` `j` | `up` / `down` | Se déplacer |
| `Left` `h` / `Right` `l` | `left` / `right` | Changer une valeur, changer d'onglet |
| `Home` `g` / `End` `G` | `home` / `end` | Premier / dernier |
| `PageUp` `Ctrl-u` / `PageDown` `Ctrl-d` | `page-up` / `page-down` | Une page |
| `Tab` `Space` `Ctrl-n` / `Shift-Tab` `Ctrl-p` | `cycle-next` / `cycle-prev` | Champ ou valeur suivant / précédent |
| `Enter` | `confirm` | Appliquer, ouvrir |
| `Esc` `q` | `close` | Fermer |

Dans un popup avec un champ de texte (un nom, un chemin), seules Enter, Esc et
Tab / Shift-Tab agissent ; les autres touches modifient le texte. Voir
[Popups](popups.md).

## Actions {#actions}

Les actions que vous pouvez mettre dans `[prefixed]` et `[direct]`. Chacune est
aussi une commande de la [ligne de commande](command-line.md), qui en ajoute
d'autres avec des arguments (`send`, `open`, `baud`, `replay`...).

Les commandes qui marchent sans argument vont aussi sur ces touches : `mark`,
`jump-mark`, `break`, `plot`, `profile`, `link-save`, `session-name`,
`replay-stop`, `replay-pause`, `replay-resume` et `replay-restart`. Chacune fait
ce qu'elle fait sur la ligne de commande sans argument, et attend son tour comme
une commande : voir [Actions et commandes](#actions-and-commands).

| Action | | Touche par défaut |
| --- | --- | --- |
| `quit` | Quitter maxicom | `Ctrl-q`, `Ctrl-a q`, `Ctrl-a x` |
| `toggle-input-mode` | Passer du mode ligne au mode terminal | `Ctrl-a m` |
| `toggle-local-echo` | Activer ou non local echo | `Ctrl-a e` |
| `toggle-line-wrap` | Changer le retour à la ligne | `Ctrl-a w` |
| `toggle-add-cr` | Lire un LF reçu comme CR LF | `Ctrl-a u` |
| `toggle-add-lf` | Lire un CR reçu comme CR LF | `Ctrl-a a` |
| `toggle-display-timestamp` | Montrer ou non les timestamps | `Ctrl-a t` |
| `toggle-text-encoding` | Changer l'encodage du texte | `Ctrl-a O` |
| `toggle-indent-wrap` | Changer le début de la suite d'une ligne coupée | — |
| `toggle-display-mode` | Changer le mode d'affichage | — |
| `toggle-display-raw` | Changer la vue du panneau des octets bruts | `Ctrl-a B` |
| `screenshot-bytes` | Capture d'écran du terminal avec ses couleurs | `Ctrl-a k` |
| `screenshot-text` | Capture d'écran du terminal en texte simple | `Ctrl-a K` |
| `help` | Ouvrir l'aide | `Ctrl-a z` |
| `settings` | Ouvrir les réglages | `Ctrl-a o`, `Ctrl-a s` |
| `record` | Lancer / arrêter un enregistrement (texte ou complet) | `Ctrl-a l` |
| `resize-dialog` | Régler la taille du terminal | `Ctrl-a W` |
| `auto-resize-remote` | Donner à l'appareil la taille de l'émulateur | `Alt-r` (mode terminal) |
| `auto-resize-remote-line` | Donner à l'appareil la largeur de la vue du mode ligne | `Alt-r` (mode ligne) |
| `auto-resize-emulator` | Adapter l'émulateur à la vue | `Ctrl-a E` |
| `link-settings` | Ouvrir les réglages du lien | `Ctrl-a p` |
| `enter-copy-mode` | Entrer en mode copie | `Ctrl-a [`, `Ctrl-a b` |
| `enter-search` | Chercher dans l'historique | `Ctrl-a /` |
| `enter-search-backward` | Chercher dans l'historique depuis la fin | `Ctrl-a ?` |
| `scroll-up` | Monter d'une ligne | `Ctrl-a Up` |
| `scroll-down` | Descendre d'une ligne | `Ctrl-a Down` |
| `scroll-to-bottom` | Aller tout en bas | `Shift-End` |
| `scroll-to-top` | Aller tout en haut | `Shift-Home` |
| `page-up` | Monter d'une page | `Shift-PageUp`, `Ctrl-a PageUp` |
| `page-down` | Descendre d'une page | `Shift-PageDown`, `Ctrl-a PageDown` |
| `pan-right` | Pan vers la droite | `Ctrl-a Right` |
| `pan-left` | Pan vers la gauche | `Ctrl-a Left` |
| `pan-home` | Pan jusqu'au début de la ligne | `Ctrl-a 0` |
| `pan-end` | Pan jusqu'à la fin de la ligne | `Ctrl-a $` |
| `pan-side-right` | Pan du panneau latéral vers la droite | `Ctrl-a Shift-Right` |
| `pan-side-left` | Pan du panneau latéral vers la gauche | `Ctrl-a Shift-Left` |
| `scroll-side-up` | Monter le panneau latéral d'une ligne | `Ctrl-a Shift-Up` |
| `scroll-side-down` | Descendre le panneau latéral d'une ligne | `Ctrl-a Shift-Down` |
| `page-side-up` | Monter le panneau latéral d'une page | `Ctrl-a Shift-PageUp` |
| `page-side-down` | Descendre le panneau latéral d'une page | `Ctrl-a Shift-PageDown` |
| `side-grow` | Agrandir le panneau latéral de 1 % | — |
| `side-shrink` | Rétrécir le panneau latéral de 1 % | — |
| `side-grow-5` | Agrandir le panneau latéral de 5 % | `Ctrl-a <` |
| `side-shrink-5` | Rétrécir le panneau latéral de 5 % | `Ctrl-a >` |
| `clear` | Effacer la vue, l'historique restant au-dessus | `Ctrl-a c` |
| `clear-history` | Effacer l'historique | `Ctrl-a C` |
| `sessions` | Ouvrir les sauvegardes de session | `Ctrl-a j` |
| `directory` | Ouvrir le répertoire : les ports série où aller | `Ctrl-a d` |
| `exit-prefix` | Quitter le préfixe | — |
| `toggle-attach` | Détacher / rattacher le lien | `Ctrl-a D` |
| `attach` | Rattacher le lien, la suite de la ligne attendant son ouverture | — |
| `detach` | Détacher le lien | — |
| `reload-config` | Recharger les fichiers de configuration | `Ctrl-a r` |
| `redraw` | Redessiner tout l'écran, pour effacer des restes | `Ctrl-a R`, `Ctrl-a Ctrl-l` |
| `toggle-mouse` | Activer ou non la souris | `Ctrl-a M` |
| `command-line` | Ouvrir la ligne de commande | `Ctrl-a :` |
| `cancel` | Arrêter le transfert de fichier et les commandes en attente | — |
| `toggle-triggers` | Armer / désarmer les triggers | — |
| `triggers` | Ouvrir les triggers | `Ctrl-a T` |
| `profiles` | Ouvrir les profils | `Ctrl-a P` |
| `plot-freeze` | Figer / libérer la courbe, ses données étant toujours collectées | `Ctrl-a G` |
| `plot-next` | Montrer la courbe suivante de plots.toml, la première après la dernière | — |
| `plot-prev` | Montrer la courbe précédente de plots.toml, la dernière avant la première | — |
| `dismiss-notification` | Fermer la notification du haut | `Ctrl-a n` |
| `dismiss-notifications` | Fermer toutes les notifications | `Ctrl-a N` |
| `notifications` | Ouvrir les notifications affichées depuis le début, pour en relire une | — |
| `marks` | Ouvrir les marques : une lettre saute à sa marque | `Ctrl-a '` |
| `prev-mark` | Aller à la marque au-dessus | `Ctrl-a (` |
| `next-mark` | Aller à la marque en dessous | `Ctrl-a )` |
