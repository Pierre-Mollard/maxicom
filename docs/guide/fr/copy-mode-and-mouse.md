# Mode copie et souris {#copy-mode-and-mouse}

## Défilement {#scrolling}

| Touche | Fait défiler |
| --- | --- |
| `Shift-PageUp` / `Shift-PageDown` | D'une page vers le haut / le bas |
| `Shift-Home` | Tout en haut |
| `Shift-End` | Retour à la sortie en direct |
| `Ctrl-a PageUp` / `Ctrl-a PageDown` | D'une page vers le haut / le bas |
| `Ctrl-a Up` / `Ctrl-a Down` | D'une ligne vers le haut / le bas |
| `PageUp` / `PageDown` | D'une page, en mode ligne seulement |
| La molette | La vue sous le pointeur : l'historique ou le panneau des octets bruts |

Les touches en `Shift-` marchent sans le préfixe.

La barre d'état montre où vous êtes : `TOP`, `42%` ou `BOT`. Un clic dessus vous
ramène à la sortie en direct, comme `Shift-End`.

Les données qui arrivent pendant que vous êtes plus haut ne déplacent pas la
vue.

## Mode copie {#copy-mode}

Le mode copie met un curseur dans l'historique, pour sélectionner du texte au
clavier. Entrez-y avec `Ctrl-a [` ou `Ctrl-a b`. Le badge du mode, dans la barre
d'état, affiche `COPY` et devient magenta. Il marche de la même façon en mode
ligne et en mode terminal.

Le curseur démarre là où vous regardez : au début de la ligne du bas de la vue
si vous êtes remonté. Depuis la vue en direct, il démarre en mode ligne sur la
dernière ligne, celle en train d'arriver s'il y en a une ; en mode terminal, sur
le curseur de l'appareil, ou sur la dernière ligne avec du texte si ce curseur
est sur une rangée vide.

![Le mode copie en mode ligne : deux lignes sélectionnées, le badge du mode en magenta](../images/copy-mode.png)

### Touches {#keys}

| Touche | Effet |
| --- | --- |
| `h` `j` `k` `l`, flèches | Déplacer le curseur |
| `w` `b` `e`, `W` `B` `E`, `ge` `gE` | Se déplacer par mot, comme dans vi |
| `0` `^` / `$` | Début / fin de la ligne |
| `gg` / `G` | Haut / bas de l'historique |
| `Ctrl-u` `Ctrl-b` / `Ctrl-d` `Ctrl-f`, PageUp / PageDown | Une page vers le haut / le bas |
| `Ctrl-y` / `Ctrl-e` | Faire défiler la vue d'une ligne ; le curseur reste. Avec le curseur dans le panneau des octets bruts du mode terminal, c'est le panneau qui défile |
| `v` ou Space | Commencer une sélection au curseur |
| `V` | Sélectionner des lignes entières |
| `iw` `aw` `i"` `i(` `i[` `i{`... | Sélectionner un mot, ou l'intérieur de guillemets ou de parenthèses |
| `y` ou Enter | Copier la sélection et sortir |
| `Y` | Copier les octets de la sélection, comme le panneau des octets bruts les montre |
| `gx` | En mode terminal, copier le [lien](terminal-mode.md#links) sous le curseur |
| Tab | Amener le curseur dans le panneau des octets bruts, et revenir |
| `,` | Marquer la ligne du curseur : tapez ensuite une lettre, voir [Marques](marks.md) |
| `'` | Ouvrir le popup des marques, où une lettre y saute |
| `(` / `)` | Aller à la marque au-dessus / en dessous |
| `/` / `?` | Chercher vers l'avant / l'arrière depuis le curseur, voir [Recherche](search.md) |
| `n` / `N` | Résultat suivant de la dernière recherche / dans l'autre sens |
| `z` / `Z` | Replier ou déplier les [commentaires](comments.md) de la ligne du curseur / tous |
| `q` ou Esc | Sortir |

### Dans le panneau des octets bruts {#in-the-raw-side-panel}

Quand le [panneau des octets bruts](raw-side-panel.md) est affiché, le curseur
et la sélection se voient dans les deux panneaux. Tab fait passer le curseur de
l'un à l'autre.

- En mode ligne, les rangées du panneau sont celles du texte : un caractère et
  ses octets sont côte à côte.
- En mode terminal, le panneau est un dump de tous les octets reçus, et [la
  trace des octets](raw-side-panel.md#the-byte-trace) montre les octets du
  curseur dans le dump, ou la cellule de l'octet du dump à l'écran.

### La vue pendant la copie {#the-view-while-copying}

Le mode copie garde la vue immobile pendant que des données arrivent : votre
sélection reste en place. Quitter le mode copie (Esc, ou une copie) vous ramène
à la sortie en direct.

Si vous étiez remonté avant d'entrer en mode copie, la vue reste où vous l'avez
laissée.

Sur une vue plus large que l'écran, le curseur déplace la vue sur le côté en
même temps que lui. Quitter le mode copie rend le pan que vous aviez en entrant.

### La ligne en train d'arriver {#the-line-still-coming-in}

En mode ligne, la ligne que l'appareil est encore en train d'envoyer (un prompt,
une barre de progression) est une ligne comme les autres en mode copie. Le
curseur y va, et les touches et la souris y sélectionnent du texte, aussi dans
le panneau des octets bruts. Une copie prend ce qui est déjà arrivé.

Une sélection sur cette ligne reste sur les mêmes caractères pendant que la
suite arrive, et une fois la fin de ligne reçue. Si l'appareil recommence la
ligne avec un CR seul, comme une barre de progression, une copie s'arrête à sa
nouvelle fin.

Le mode copie ne voit cette ligne que si le mode ligne la montre : avec
`show_partial_rx` activé (par défaut), et une fois que autre chose que des
espaces est arrivé. Une [recherche](search.md) n'y trouve pas de texte avant que
la ligne soit finie.

### Où va la copie {#where-the-copy-goes}

Une copie va dans le presse-papiers du système à travers votre terminal, avec la
séquence OSC 52. Votre terminal doit l'autoriser :

- Windows Terminal, kitty, WezTerm, Alacritty et iTerm2 le font ;
- dans tmux, ajoutez `set -g set-clipboard on`.

Une notification dit combien de caractères ont été copiés. Pour copier sans
elle, mettez `notify_copy = false` dans `[ui]` : seule une erreur du
presse-papiers s'affiche encore. maxicom garde aussi la dernière copie pour lui,
pour la coller avec un clic droit ou un clic du milieu.

### Dans tmux {#inside-tmux}

Dans tmux, `prefix [` ouvre le mode copie de tmux. Il ne voit que ce qui est à
l'écran, pas l'historique de maxicom. Vous pouvez faire ouvrir à ces mêmes
touches le mode copie de maxicom dans les panneaux où il tourne, et celui de
tmux partout ailleurs, comme vim-tmux-navigator partage des touches entre vim et
tmux. Cela marche aussi quand maxicom tourne sur un autre ordinateur, par ssh.

Ajoutez ceci au `~/.tmux.conf` de l'ordinateur où vous lancez tmux, puis
rechargez-le avec `tmux source-file ~/.tmux.conf` :

```tmux
# prefix [ and prefix PageUp go to maxicom when it runs in the pane
maxicom_pane='#{&&:#{alternate_on},#{m:maxicom:*,#{pane_title}}}'
bind-key '['   if-shell -F "$maxicom_pane" 'send-keys C-a ['     'copy-mode'
bind-key PPage if-shell -F "$maxicom_pane" 'send-keys C-a PPage' 'copy-mode -u'
```

| Touche | Dans un panneau de maxicom | Dans les autres panneaux |
| --- | --- | --- |
| `prefix [` | Ouvre le mode copie de maxicom | Ouvre le mode copie de tmux |
| `prefix PageUp` | Remonte maxicom d'une page | Ouvre le mode copie de tmux, une page plus haut |

La molette ne demande rien : avec l'option `mouse` de tmux activée, elle fait
déjà défiler maxicom.

#### Comment tmux trouve maxicom {#how-tmux-finds-maxicom}

tmux reçoit vos touches en premier et ne peut rien demander à maxicom. C'est
donc maxicom qui le lui dit : pendant qu'il tourne, il donne au panneau le
[titre](#the-windows-title) `maxicom:` suivi du nom du lien. Le raccourci
vérifie deux choses :

| Condition | Pourquoi |
| --- | --- |
| `m:maxicom:*,#{pane_title}` | Le titre du panneau commence par `maxicom:` |
| `alternate_on` | Un programme en plein écran tourne : un shell qui aurait ce titre par hasard ne compte pas |

Quand les deux sont vraies, tmux envoie `Ctrl-a [` au panneau, comme si vous
l'aviez tapé.

#### Par ssh {#over-ssh}

Imaginons tmux sur votre portable, `ssh bench` dans un panneau, et maxicom sur
le banc. tmux n'y voit que le programme `ssh`, mais le titre fait partie de ce
que maxicom affiche : il revient donc à travers ssh. C'est pareil avec `sudo` et
les conteneurs.

- Le raccourci va sur votre portable. Le banc n'a besoin de rien dans sa config
  tmux, seulement d'un maxicom qui donne le titre.
- Si vous lancez aussi tmux sur le banc, maxicom y donne son titre au panneau de
  ce tmux-là. Mettez le raccourci dans le `~/.tmux.conf` du banc, et utilisez le
  préfixe de ce tmux.
- Si la connexion ssh tombe pendant que maxicom tourne, le panneau peut garder
  son titre et rester en plein écran : tmux le prend toujours pour maxicom.
  Lancez `reset; tput rmcup` dans ce panneau : il quitte le plein écran, et les
  touches ouvrent de nouveau le mode copie de tmux.

#### Quand ça ne marche pas {#when-it-doesnt-work}

| À vérifier | Que faire |
| --- | --- |
| Le titre | Avec maxicom ouvert, lancez `tmux list-panes -F '#{pane_title}'` depuis un autre panneau de la fenêtre. Un `maxicom: ...` doit être dans la liste |
| `set_window_title` dans `[ui]` de maxicom | Doit valoir `true`, sa valeur par défaut, là où maxicom tourne |
| `allow-set-title` dans tmux | Doit être activé, comme par défaut, dans les versions qui l'ont |
| Le [préfixe](keybindings.md#the-prefix) de maxicom | Si vous l'avez changé, mettez le vôtre à la place de `C-a` |
| La touche du mode copie de tmux | Si la vôtre n'est pas `[`, réglez celle-là à la place |

### Le titre de la fenêtre {#the-windows-title}

Pendant qu'il tourne, maxicom donne à la fenêtre de votre terminal, à son onglet
ou au panneau tmux le nom du lien utilisé : `maxicom: bench-board` pour un
[lien enregistré](saved-links.md), sinon `maxicom: ttyUSB0` d'après son adresse.
Il change quand vous ouvrez un autre lien, et votre propre titre revient quand
vous quittez. Un terminal qui ne sait pas garder les titres revient à celui par
défaut.

Pour ne pas toucher au titre, mettez `set_window_title = false` dans `[ui]`. Le
raccourci tmux ci-dessus ne trouve alors plus maxicom.

### Couleurs {#colors}

`[ui.selection]`, dans le thème, donne le style de la sélection. Quand le
curseur est dans le panneau des octets bruts, c'est `[ui.selection_raw]` qui est
utilisé, et le badge devient rouge.

Quand le [panneau des octets bruts](raw-side-panel.md) est affiché, le panneau
sans curseur montre la sélection dans une version plus sombre de la même
couleur : `[ui.selection_ghost]` pour une sélection faite dans le texte,
`[ui.selection_raw_ghost]` pour une faite dans le panneau. La couleur dit de
quel côté vient la sélection, la luminosité où est le curseur.

Dans ce panneau, le fantôme du curseur est au bout de la sélection. Sa couleur y
est mélangée avec celle de la sélection : la cellule se lit donc toujours comme
sélectionnée. Il faut pour cela deux couleurs en valeurs RGB, comme celles par
défaut : avec une couleur nommée comme `Magenta`, c'est la couleur du fantôme
qui est utilisée. Voir [Thème](theme.md).

## Souris {#mouse}

### Sélectionner du texte {#selecting-text}

| Action | Copie |
| --- | --- |
| Glisser | Ce que vous avez couvert, quand vous relâchez |
| Double-clic | Le mot |
| Triple-clic | La ligne |

### Cliquer dans l'historique {#clicking-in-the-history}

- En mode ligne, un clic entre en mode copie sur la cellule cliquée.
- En mode terminal, un clic ne fait que donner le focus : ce que vous tapez va
  toujours vers l'appareil. Un clic sur un [lien](terminal-mode.md#links) le
  copie.
- En mode copie, un clic déplace le curseur.
- Un clic sur un [commentaire](comments.md) le replie ou le déplie, dans tous
  les modes.

Le clic qui amène la fenêtre de maxicom au premier plan ne sélectionne rien. Il
faut pour cela un terminal qui signale les changements de focus, comme Windows
Terminal et la plupart des autres.

Quand un programme de l'appareil demande la souris (vim, htop), c'est lui qui
reçoit les clics, hors du mode copie.

### Menu du clic droit {#right-click-menu}

Un clic droit ouvre, sous le pointeur, un menu des actions principales : changer
de mode, Help, Settings, Directory, Search, Record (ou Stop recording),
Screenshot et Terminal size (mode terminal), Sessions, Triggers, Clear, Clear
history, Back to live (pendant un replay), Reload config, Quit.

Quand vous êtes remonté ou en mode copie, il a aussi Add mark, qui marque la
ligne cliquée ; et tant qu'il y a des marques, Marks…, qui ouvre leur popup.
Voir [Marques](marks.md).

Sur le [panneau des octets bruts](raw-side-panel.md) ou une [courbe](plots.md),
il commence par Close raw panel ou Close plot, qui cache ce panneau, et ne
propose pas de changer de mode.

### Coller avec le clic droit {#right-click-paste}

Là où vous tapez, un clic droit colle la dernière copie au lieu d'ouvrir le
menu :

- en mode ligne, sur la zone de saisie, dans celle-ci ;
- en mode terminal, sur la rangée du curseur de l'écran en direct, vers
  l'appareil.

### Coller avec le clic du milieu {#middle-click-paste}

Un clic du milieu colle la dernière copie n'importe où dans la fenêtre, comme
dans les terminaux Linux : dans la zone de saisie en mode ligne, vers l'appareil
en mode terminal. Il ne fait rien sur un popup, ni avant votre première copie.

Il colle la dernière copie de maxicom, pas le presse-papiers du système. Quand
le programme de l'appareil utilise la souris, le clic du milieu va à lui, comme
le clic droit.

En mode terminal, le collage va droit à l'appareil. Si un clic du milieu arrive
par accident (la molette enfoncée, une tape sur un touchpad), ou si l'appareil
prend toute entrée pour une commande, mettez `middle_click_paste = false` dans
`[ui]` : le clic du milieu ne fait alors plus rien.

### Ce qui réagit aussi aux clics {#what-else-reacts-to-clicks}

Les blocs de la barre d'état, `SCROLL +n` et `PAN +n` dans le titre de
l'historique, les champs, onglets et boutons des popups, et les notifications.

### Désactiver la souris {#turning-the-mouse-off}

`mouse`, dans `[ui]` (`true` par défaut), active la souris. `Ctrl-a M`, ou `Z`
dans le popup des réglages, l'active ou la désactive.

Sans la souris, la sélection de votre terminal marche comme d'habitude. Beaucoup
de terminaux vous laissent aussi leur propre sélection pendant que vous tenez
Shift, même avec la souris activée.
