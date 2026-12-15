# Panneau des octets bruts {#raw-side-panel}

Le panneau des octets bruts montre les octets tels qu'ils arrivent sur le fil, à
côté du texte. Il révèle ce que le décodage, les couleurs et l'écran cachent :
un `\r` en trop, un `0x00`, une séquence d'échappement, un problème de framing.
Le mode ligne montre chaque ligne à côté de ses octets ; le mode terminal montre
tous les octets reçus dans un dump, voir [En mode terminal](#in-terminal-mode).

![Le mode ligne avec le panneau des octets bruts en hexa : chaque ligne à côté de ses octets](../images/raw-side-panel.png)

En mode terminal, le dump est relié à l'écran. Sélectionnez du texte à l'écran
et ses octets s'allument dans le dump, avec les séquences d'échappement autour ;
mettez le curseur sur un octet et le caractère qu'il a dessiné s'allume à
l'écran. Vous voyez ce que l'appareil a envoyé derrière chaque caractère, dans
un dump hexa que vous pouvez parcourir, fouiller et copier, sans quitter le
terminal ni capturer la ligne avec un autre outil.

![Le mode terminal avec le dump en hexa : l'adresse 192.168.1.42 sélectionnée à l'écran, ses octets et les séquences de couleur autour allumés dans le dump](../images/terminal-dump.png)

Il permet de trouver, entre autres :

- les lignes finies par `\n` seul, ou par `\r\r\n` ;
- les codes couleur ou les mouvements de curseur d'un logger qui brouillent
  l'écran ;
- ce que l'écran ne peut pas montrer : un `0x00`, un `0xFF`, un caractère UTF-8
  cassé par un mauvais baud rate ;
- des données binaires au milieu du texte, venues d'un bootloader ou d'un
  protocole ;
- les octets qu'une barre de progression réécrit sans cesse sur la même rangée.

Une [courbe](plots.md) s'affiche en bas, sous ce panneau ; réglée du même côté,
elle prend la place du panneau tant qu'elle est affichée.

## L'afficher {#showing-it}

`Ctrl-a B`, ou `B` dans le popup des réglages, fait défiler les valeurs de
`view` dans `[raw_side]` :

| Vue | Montre chaque octet en |
| --- | --- |
| `off` (par défaut) | Le panneau est caché |
| `hex` | Hexadécimal |
| `octal` | Octal |
| `binary` | Bits |

`-H` au démarrage l'ouvre en hexa. Un clic droit sur le panneau propose Close
raw panel, qui le cache.

## Le lire {#reading-it}

### En mode ligne {#in-line-mode}

Le panneau suit l'historique : ses rangées sont les mêmes lignes, donc une ligne
et ses octets restent côte à côte quand vous défilez. Les touches qui font
défiler le dump du mode terminal font défiler les deux : `Ctrl-a Shift-Up` /
`Ctrl-a Shift-Down` d'une rangée, `Ctrl-a Shift-PageUp` /
`Ctrl-a Shift-PageDown` d'une page.

### En mode terminal {#in-terminal-mode}

L'écran ne garde pas les octets qui l'ont dessiné : CR et LF déplacent le
curseur, du texte est écrit par-dessus un autre, un effacement ou un titre de
fenêtre ne laisse rien. En mode terminal, le panneau montre donc tous les octets
reçus, dans leur ordre d'arrivée, dans un dump comme celui de `xxd` :

```text
00000000  1B 5B 33 32 6D 6F 6B 1B 5B 30 6D 0D 0A 24 20 F1  .[32mok.[0m..$ .
00000010  0D 0A                                            ..
```

- La position du premier octet de la ligne, en hexa. Elle reste en place quand
  le panneau se déplace sur le côté.
- Les octets, dans la vue du panneau.
- Leur texte : l'ASCII imprimable tel quel, tout autre octet en `.`.

Chaque ligne contient le même nombre d'octets, le plus possible selon la largeur
du panneau, par groupes de 8, au moins 8. Quand même 8 ne tiennent pas, ce qui
est fréquent en binaire, `Ctrl-a Shift-Left` / `Ctrl-a Shift-Right` le déplacent
sur le côté.

Le dump défile tout seul, séparément de l'écran :

- avec la molette au-dessus de lui, ou sa propre barre de défilement dans sa
  colonne de droite ;
- avec `Ctrl-a Shift-Up` / `Ctrl-a Shift-Down`, une ligne, et
  `Ctrl-a Shift-PageUp` / `Ctrl-a Shift-PageDown`, une page. Le préfixe reste
  actif entre elles : `Ctrl-a` une fois, puis `Shift-Up` autant de fois que
  nécessaire, voir [Le préfixe](keybindings.md#the-prefix) ;
- en mode copie avec le curseur dedans, `Ctrl-y` / `Ctrl-e`, sans bouger le
  curseur.

Il suit les octets qui arrivent tant qu'il montre sa dernière ligne, et y
revient quand l'écran revient au direct : une touche tapée, ou l'écran
redescendu jusqu'à sa fin.

Une ligne du dump et la rangée de l'écran à côté ne sont pas le même texte : un
octet peut redessiner une rangée bien plus haut, et une barre de progression
réécrit sans cesse la même. En mode copie, [la trace des
octets](#the-byte-trace) montre quels octets ont dessiné quelle cellule.

maxicom garde les `rx_bytes` derniers octets reçus (48 Mo par défaut), les plus
anciens sont supprimés d'abord. Il les garde quel que soit le mode affiché : de
retour en mode terminal, le dump montre aussi ce qui est arrivé en mode ligne.
Effacer l'historique (`Ctrl-a C`) le vide, dans les deux modes.

Quand ses rangées sont plus larges que le panneau, `Ctrl-a Shift-Left` /
`Ctrl-a Shift-Right` le déplacent sur le côté.

### Couleurs des octets {#byte-colors}

Les octets sont colorés selon ce qu'ils sont dans
l'[encodage](encoding-and-newlines.md), avec la section `[raw_inspector]` du
thème :

| Entrée | Octets |
| --- | --- |
| `byte_ascii` | L'ASCII imprimable |
| `byte_text` | Les octets des autres caractères : un caractère UTF-8 de plusieurs octets, ou `0x80` et plus en `latin1` et `cp437` |
| `byte_invalid` | Les octets qui ne forment aucun caractère : un caractère UTF-8 cassé (affiché `�`), `0xFF` en UTF-8, `0x80` et plus en `ascii` |
| `byte_whitespace` | `\n`, `\r`, `\t` |
| `byte_escape` | `0x1B`, l'ESC qui commence les séquences d'échappement |
| `byte_null` | `0x00` |
| `byte_control` | Les autres octets de contrôle, et `0x80` à `0x9F` en `latin1` |

Un caractère coupé par la fin d'une rangée est lu en entier, avec ses octets de
la rangée suivante. Un caractère qui attend encore ses derniers octets s'affiche
comme du texte.

## Copier et chercher des octets {#copying-and-searching-bytes}

En [mode copie](copy-mode-and-mouse.md#copy-mode), Tab amène le curseur dans le
panneau pour sélectionner des octets, et le ramène. En mode terminal, il arrive
sur le fantôme de la [trace des octets](#the-byte-trace) quand il y en a un. Une
[recherche d'octets](search.md#byte-search) prend des octets écrits dans la vue
en cours du panneau.

En mode ligne, le curseur se déplace dans les octets de la ligne et `Y` copie
les octets d'une sélection comme le panneau les montre.

En mode terminal, le curseur se déplace dans le dump, octet par octet :

| Touches | Effet |
| --- | --- |
| `h` `l`, Left Right | L'octet d'avant / d'après |
| `j` `k`, Down Up | Le même octet une ligne plus bas / plus haut |
| `0` `^` / `$` | Début / fin de la ligne |
| `gg` / `G` | Le premier / dernier octet gardé |
| `Ctrl-u` `Ctrl-b` / `Ctrl-d` `Ctrl-f`, PageUp / PageDown | Une page plus haut / plus bas |
| `v` / `V` | Sélectionner des octets / des lignes entières |
| `Ctrl-y` / `Ctrl-e` | Faire défiler le dump d'une ligne ; le curseur reste |
| `y` ou Enter | Copier la sélection comme le panneau la montre, dans sa vue |
| `Y` | Copier les octets de la sélection tels que reçus, lus en UTF-8 |

La souris sélectionne dans le dump comme à l'écran : glissez sur les octets ou
leur texte, et relâcher copie. Maintenu au-delà du bord du panneau, le
glissement fait défiler le dump.

Une recherche d'octets parcourt tous les octets gardés, et trouve ce que l'écran
ne montre pas, comme un `F1` dessiné `�`. Ses résultats sont marqués dans le
dump, et `n` / `N` y amènent le curseur du dump, même si la recherche a commencé
à l'écran. Une recherche de texte déplace le curseur de l'écran. Avec le panneau
caché, une recherche d'octets ne trouve rien et le dit.

## La trace des octets {#the-byte-trace}

En mode terminal, maxicom se souvient de quels octets reçus ont dessiné quelle
cellule de l'écran : c'est la trace des octets. En [mode
copie](copy-mode-and-mouse.md#copy-mode), chaque panneau montre où est le
curseur de l'autre.

Avec le curseur à l'écran, le dump montre les octets qui sont derrière la
cellule du curseur :

| Style | Octets |
| --- | --- |
| `cursor_ghost` | Le caractère que montre la cellule : le dernier écrit là |
| `cursor_ghost_old`, plus sombre | Les caractères écrits là avant, jusqu'à 32 : une barre de progression réécrit sans cesse les mêmes cellules |

Avec le curseur dans le dump, l'écran montre la cellule dessinée par son octet :

| Style | Cellule |
| --- | --- |
| `cursor_ghost` | Elle montre encore le caractère de cet octet |
| `cursor_ghost_old`, plus sombre | Quelque chose a été écrit par-dessus depuis |

Un octet qui ne dessine rien, un octet de contrôle ou une partie d'une séquence
d'échappement, n'a pas de cellule. Un octet reçu pendant que le mode terminal ne
recevait pas les octets n'en a pas non plus (mode désactivé par `disabled_mode`,
ou caché avec `dual_mode_buffering = "active_only"`).

Quand le curseur bouge, l'autre panneau garde son fantôme dans la moitié
centrale de ce qu'il montre : il ne bouge pas tant que le fantôme y est, et le
recentre quand il en sortirait. Les octets qui arrivent ne le ramènent pas, et
un panneau défilé à la main reste en place jusqu'au prochain mouvement du
curseur. Tab met le curseur sur son fantôme : depuis l'écran, sur les octets que
montre la cellule ; depuis le dump, sur la cellule que son octet montre encore.

Une sélection s'affiche aussi dans l'autre panneau, comme son fantôme :

- sélectionnée à l'écran, le dump montre en `selection_ghost` les octets qui la
  composent : ceux des caractères sélectionnés et, entre eux, ceux qui ne
  dessinent rien, les couleurs et les fins de ligne, mais pas les octets qui ont
  dessiné un autre texte ;
- sélectionnée dans le dump, l'écran montre en `selection_raw_ghost` les
  cellules que ces octets ont dessinées, plus sombres là où quelque chose a été
  écrit par-dessus : elles sont toujours sélectionnées.

Sur un octet ou une cellule sélectionnés, le fantôme du curseur mélange sa
couleur avec celle de la sélection, voir
[Couleurs](copy-mode-and-mouse.md#colors).

Sur une sélection de l'écran, `Y` copie les octets que le dump montre pour elle,
comme le panneau les montre, en hexa si le panneau est fermé : la trace est
gardée dans les deux cas. Sans trace pour elle (trace désactivée, octets
supprimés ou déplacés), `Y` copie les octets que l'écran reconstruit à partir de
ses cellules : le texte et ses couleurs, mais pas les octets reçus, et maxicom
vous en avertit.

Une cellule ne montre aucun octet quand rien de tracé n'a dessiné ce qu'elle
montre maintenant :

- elle est vide, ou effacée ;
- ses octets ont été supprimés, au-delà des octets gardés (voir [En mode
  terminal](#in-terminal-mode)) ;
- un programme plein écran a déplacé son texte : une zone de défilement, des
  lignes insérées ou supprimées, ou l'alternate screen qui défile. maxicom ne
  montre alors aucun octet plutôt que de faux. Pour la même raison, un octet
  dont le texte a bougé montre son ancienne cellule, comme réécrite.

La trace prend jusqu'à 256 octets par rangée de `terminal_mode.history_size`
(environ 25 Mo par défaut) et un peu de temps sur un lien rapide : un lien TCP
ou un replay qui inonde maxicom. `Y` dans le popup des réglages,
`set byte-trace on|off`, ou `byte_trace = false` dans `[terminal_mode]` la
désactive : rien n'est enregistré et la mémoire est rendue. Réactivée, elle
trace les octets reçus à partir de là.

## Taille et position {#size-and-position}

| Réglage de `[raw_side]` | Défaut | Effet |
| --- | --- | --- |
| `split_percent` | `40` | La part de la place qu'il prend, de 10 à 85 |
| `orientation` | `"right"` | Où il se met : `right` ou `bottom` |

En mode terminal, la première fois que le dump s'affiche à droite, le panneau
prend la taille qui contient juste 8 octets par ligne, si la place le permet ;
le mode ligne garde aussi cette taille.

Pour le redimensionner pendant que maxicom tourne :

- faites glisser sa bordure à la souris ;
- `Ctrl-a <` / `Ctrl-a >` l'agrandissent ou le rétrécissent de 5 % ; en mode
  terminal, avec le panneau à droite, juste assez pour 8 octets de plus ou de
  moins par ligne du dump, sans colonne vide (de 1 % quand aucun autre groupe de
  8 ne tient) ;
- les actions `side-grow` / `side-shrink` le font de 1 %, pour une touche à
  vous.

La nouvelle taille dure jusqu'à ce que vous quittiez ; `config.toml` garde sa
valeur.

Une [courbe](plots.md#size-and-position) a sa propre place et sa propre taille,
`[plot_side]`.
