# Mode terminal {#terminal-mode}

Le mode terminal est un émulateur de terminal (VT100 / xterm, avec la crate
`vt100`). Les couleurs de l'appareil, les mouvements du curseur et les
programmes plein écran (vim, less, top, menuconfig) s'affichent comme dans un
terminal local.

Chaque touche part vers l'appareil dès que vous la tapez. Enter envoie CR, et
les flèches et les touches de fonction envoient leurs séquences d'échappement,
dans le mode de touches curseur demandé par le programme.

Le mode terminal est le mode par défaut (`mode = "terminal"`). `Ctrl-a m` passe
en mode ligne et en revient.

![Le mode terminal avec un gestionnaire de processus plein écran sur une carte](../images/terminal-mode.png)

## Taille de l'écran {#screen-size}

L'écran émulé a sa propre taille, en rangées et en colonnes, qui peut être
différente de celle de la vue : c'est la taille pour laquelle un programme de
l'appareil dessine.

L'appareil n'apprend pas cette taille tout seul, car une ligne série n'a pas de
signal de redimensionnement (voir [Shells série](#serial-shells) pour la lui
donner). La changer ne change donc que ce que maxicom peut montrer. Exception :
un programme qui demande à maxicom des [rapports de
taille](#size-reports-from-programs) reçoit chaque nouvelle taille.

Une ligne plus large que l'écran revient à la ligne à la largeur de l'écran.
Quand l'écran devient plus étroit, ses rangées sont coupées à la nouvelle
largeur. `grow_only` et `auto` ne laissent jamais cela arriver à une ligne, ni à
l'écran ni dans l'historique. Les autres modes peuvent couper de longues lignes.

Le mode par défaut, `auto`, convient à la plupart des usages : l'écran suit la
fenêtre, ne devient jamais plus petit que la taille pour laquelle la plupart des
appareils dessinent, et ne coupe jamais une ligne. Les lignes reviennent à la
ligne là où vous les voyez, et l'écran reprend la taille de la fenêtre une fois
le contenu plus large disparu.

Pour un appareil dont les programmes dessinent en plein écran sans l'alternate
screen (menus, éditeurs, `top` avec un type de terminal `vt100` ou `linux`), et
si vous avez donné une taille plus grande à l'appareil, `grow_only` est le choix
le plus sûr : l'écran ne devient jamais plus petit que ce qui a été dessiné pour
lui. Il coûte de la mémoire et de la vitesse dès que la fenêtre a été agrandie,
même un instant, car chaque ligne garde la plus grande largeur.

### Mode de dimension {#dimension-mode}

`dimension_mode`, dans `[terminal_mode]`, décide de la taille de l'écran. `S`
dans le popup des réglages passe de l'un à l'autre.

| Mode | Taille | Peut couper de longues lignes |
| --- | --- | --- |
| `auto` (par défaut) | La taille de la vue, mais jamais plus petite que `rows` x `cols`, que le contenu sous le curseur ou que la rangée la plus large de l'écran. Quand des lignes de l'historique plus larges que l'écran y reviennent (la fenêtre est devenue plus haute), l'écran s'élargit d'abord pour elles. Tant qu'un programme plein écran utilise l'alternate screen, la taille ne change pas. | Non |
| `grow_only` | Grandit avec la vue, ne rétrécit jamais. Quand la fenêtre rétrécit, la vue suit le curseur. | Non |
| `match_view` | Comme `auto`, mais les lignes de l'historique plus larges que l'écran sont coupées quand elles y reviennent. | Oui, dans l'historique |
| `fixed_cols` | Les rangées de la vue, mais jamais moins que le contenu sous le curseur ; `cols` colonnes | Oui |
| `fixed` | `rows` x `cols` | Oui |

Choisir `match_view` dans le popup des réglages affiche un avertissement, car il
peut couper des lignes de l'historique.

Les lignes de l'historique plus larges que l'écran restent lisibles : la vue
peut se déplacer jusqu'à elles, et la recherche, la copie et les surlignages les
voient en entier.

`rows` et `cols`, dans `[terminal_mode]` (`24` x `80` par défaut), donnent la
taille de `fixed`, les colonnes de `fixed_cols`, et la plus petite taille de
`auto`. Ils sont lus au démarrage.

`auto` ne descend pas sous cette taille pour que les lignes restent lisibles
dans une fenêtre étroite : elles reviennent à la ligne à 80 colonnes, et la vue
se déplace pour montrer le reste. C'est aussi la taille pour laquelle la plupart
des appareils dessinent. Les colonnes comptent la barre de défilement et, si
elles sont activées, les bordures : dans une fenêtre d'exactement 80 colonnes,
l'écran est donc la vue, et il n'y a rien à déplacer.

`auto` garde sa taille pendant un programme plein écran (un éditeur, `top`, un
menu) qui utilise l'alternate screen. Les lignes de l'écran normal attendent
derrière, et elles seraient coupées si l'écran rétrécissait à ce moment-là. Une
fois le programme terminé, l'écran suit à nouveau la vue.

### Régler la taille à la main {#setting-the-size-by-hand}

`Ctrl-a W` (ou Terminal size dans le menu du clic droit) ouvre un popup avec les
rangées et les colonnes. Tapez un nombre, ou changez-le de un en un avec Left /
Right. Enter l'applique. Une taille réglée ainsi s'applique exactement comme
demandé. Depuis la [ligne de commande](command-line.md#settings) ou un script,
`resize <rows> <cols>` fait la même chose sans le popup.

`Ctrl-a E` donne tout de suite à l'écran émulé la taille de la vue.

### Un écran plus large que la vue {#a-screen-wider-than-the-view}

Vous déplacez la vue sur le côté avec `Ctrl-a Left` / `Ctrl-a Right`, ou avec
les flèches de la barre d'état (cliquez dessus ou utilisez la molette).
`Ctrl-a 0` revient au bord gauche, et `Ctrl-a $` va au bord droit de l'écran.

Autour de l'écran émulé, la vue est remplie avec `empty_fill_char` (`░` par
défaut), dans la couleur `term_outside` de la section `[terminal]` du thème.

## Scrollback {#scrollback}

`history_size`, dans `[terminal_mode]` (`100000` par défaut), dit combien de
lignes garder au-dessus de l'écran. Il est lu au démarrage.

Le scrollback est ce qui prend le plus de mémoire dans maxicom : environ
`history_size x cols x 32` octets une fois plein. 100 000 lignes de 80 colonnes
prennent environ 256 Mo ; de 250 colonnes, environ 800 Mo. Une recherche garde
aussi une copie du texte jusqu'à l'arrivée de nouvelles données, ce qui ajoutait
environ 440 Mo avec un scrollback plein de 80 colonnes. Baissez `history_size`
sur un ordinateur avec peu de mémoire : 10 000 lignes de 80 colonnes prennent
environ 26 Mo.

Ce que l'appareil envoie ne déplace jamais une vue remontée dans l'historique :
vous pouvez lire tranquillement. Ce que vous envoyez (une touche en mode
terminal, une ligne en mode ligne) ramène la vue à l'écran en direct. Voir [Mode
copie et souris](copy-mode-and-mouse.md#scrolling) pour les touches.

## Timestamps {#timestamps}

`Ctrl-a t` ajoute à gauche une colonne avec l'heure d'écriture de chaque rangée,
au format `timestamp_format`, suivie d'un `│`. Le mode ligne partage ce réglage.

## Curseur {#cursor}

Quand la fenêtre de maxicom n'a pas le focus, le curseur est dessiné comme
`unfocused_cursor_glyph` (`█`), et la bordure du cadre actif devient grise
(`border_app_unfocused` dans le thème).

Pour garder l'aspect normal en permanence, mettez `focus_effects = false` dans
`[ui]`. C'est utile quand votre terminal signale des changements de focus qu'il
ne devrait pas, ou quand vous regardez maxicom depuis une autre fenêtre. Le clic
qui ramène la fenêtre ne fait toujours que lui donner le focus : il ne
sélectionne ni ne colle rien.

## Local echo {#local-echo}

Un shell renvoie ce que vous tapez : vous le voyez donc à l'écran. Pour un
appareil qui ne le fait pas, activez `local_echo` (`Ctrl-a e`, désactivé par
défaut, partagé avec le [mode ligne](line-mode.md#local-echo)) : ce que vous
tapez et collez, et les octets envoyés par une commande ou un trigger,
s'affichent à l'écran comme si l'appareil les avait renvoyés. Enter commence une
nouvelle ligne et Backspace recule d'une colonne, où le caractère suivant
s'écrit par-dessus. Les touches envoyées comme séquences d'échappement (flèches,
touches de fonction, Alt) ne sont pas affichées : elles déplaceraient le
curseur.

L'écho ne fait pas partie de ce que l'appareil a envoyé : le panneau des octets
bruts ne le montre pas, et un enregistrement ne le contient pas. Avec un
appareil qui renvoie aussi ce qu'il reçoit, chaque caractère s'affiche deux
fois : désactivez-le.

## Backspace {#backspace}

La touche Backspace envoie DEL (`7f`), comme xterm et les consoles Linux.
Certains appareils n'effacent que sur BS (`08`), la valeur par défaut de
minicom : le caractère reste, et `^?` peut s'afficher à la place. Mettez
`backspace = "bs"` dans `[terminal_mode]`, ou appuyez sur `X` dans le popup des
réglages pour en changer pendant cette session. Ctrl-h envoie BS dans les deux
cas, et Alt-Backspace envoie ESC avant le même octet.

## Caractères affichés autrement {#characters-drawn-differently}

Quelques types de caractères sont dessinés autrement qu'ils n'ont été reçus,
pour que chaque rangée garde ses colonnes : les caractères invisibles ne sont
pas envoyés à votre terminal, et ceux dont les terminaux n'ont pas tous la même
largeur s'affichent comme un `▯` atténué. La copie et la recherche ont toujours
les vrais. [Caractères affichés autrement](drawn-characters.md) les liste, avec
les réglages qui les dessinent tels que reçus.

## Titre, presse-papiers et liens de l'appareil {#the-devices-title-clipboard-and-links}

### Titre de fenêtre {#window-title}

Un programme de l'appareil peut nommer sa fenêtre, comme un shell qui montre le
dossier en cours ou `user@host` dans l'onglet de votre terminal. maxicom garde
le dernier titre donné par l'appareil et le montre dans le titre de
l'historique, après le nom, dans les deux modes :

```text
┌ maxicom | root@board: ~ ───────────────────────────────────[?][≡][×]┐
```

Le titre de l'appareil ne prend que la place laissée par le reste, et il est
coupé pour tenir. Il est gardé jusqu'à ce que vous changiez de lien, et un
appareil l'efface avec un titre vide. Mettez `show_device_title = false` dans
`[ui]` pour ne pas l'afficher.

L'appareil peut aussi donner un nom d'icône, un second titre, plus court. La
même séquence donne en général le même texte aux deux, donc il n'est pas affiché
par défaut : mettez `show_device_icon_name = true` dans `[ui]` pour le montrer
après le titre, quand il est différent.

La [barre d'état](status-bar.md) peut montrer les deux avec `{device_title}` et
`{device_icon_name}`, que la barre par défaut n'utilise pas.

Un programme qui redemande le titre n'obtient jamais de réponse, voir [Jamais de
réponse](#never-answered).

### Copier depuis l'appareil {#copying-from-the-device}

Un programme de l'appareil peut copier du texte dans votre presse-papiers, de la
même façon que maxicom (OSC 52) : vim avec un plugin de presse-papiers, tmux sur
l'appareil, un script. C'est désactivé par défaut : un appareil, ou un fichier
binaire affiché par erreur, pourrait remplacer ce que vous avez copié sans que
vous le sachiez.

Mettez `device_clipboard = true` dans `[terminal_mode]` pour l'autoriser. Chaque
copie va alors dans votre presse-papiers comme celles de maxicom, et une
notification dit que l'appareil a copié, même avec `notify_copy` désactivé. Une
copie peut faire jusqu'à 1 Mio telle que l'appareil l'envoie (en base64, soit
environ 768 Ko de texte). Une copie plus longue n'atteint jamais votre
presse-papiers : elle est ignorée, et comptée comme un `OSC 52` quand vous
surveillez `osc` (voir [Ce que le terminal ne traite
pas](#what-the-terminal-doesnt-handle)). Un replay ou une session restaurée ne
copie jamais rien. Un programme qui demande à lire votre presse-papiers ne
l'obtient jamais, voir [Jamais de réponse](#never-answered).

### Liens {#links}

Un programme de l'appareil peut transformer un texte en lien, comme
`ls --hyperlink`, les messages d'erreur de gcc ou systemd, qui pointent vers un
fichier ou une page web (OSC 8). maxicom souligne ce texte et garde ses
couleurs.

maxicom n'ouvre jamais un lien lui-même. Il le copie, pour que vous l'ouvriez où
vous voulez :

- cliquez sur le texte du lien : son adresse va dans votre presse-papiers, et la
  notification dit `Copied the link: <address>` ;
- en [mode copie](copy-mode-and-mouse.md#copy-mode), mettez le curseur dessus et
  tapez `gx`.

Glisser sur un lien sélectionne toujours du texte, comme ailleurs. Quand un
programme de l'appareil demande la souris, c'est lui qui reçoit les clics, comme
d'habitude : utilisez alors `gx`.

Un lien dure aussi longtemps que son texte. Dès que quelque chose est écrit
par-dessus, c'est à nouveau du texte simple. maxicom garde les 4096 derniers
liens, sur l'écran principal seulement : ceux que dessinent les programmes plein
écran comme `less` ne sont pas gardés. `Ctrl-a C` (effacer l'historique) les
oublie.

Le soulignement est l'entrée `link` de la section `[terminal]` du
[thème](theme.md#terminal).

## Répondre aux requêtes de l'appareil {#answering-the-devices-queries}

Un programme de l'appareil ne voit pas son terminal. Pour en apprendre quelque
chose, il écrit une requête, une séquence d'échappement, et lit la réponse comme
si vous l'aviez tapée. Sans réponse, il attend un timeout, puis devine. Sur une
ligne série, c'est ainsi que `resize` apprend la taille, et c'est pourquoi vim
ou un shell peut s'arrêter une seconde quand rien ne répond.

maxicom répond aux requêtes courantes pour le terminal qu'il émule.

### L'activer ou le désactiver {#turning-it-on-or-off}

`answer_groups`, dans `[terminal_mode]`, liste les [groupes](#the-groups) de
requêtes auxquelles maxicom répond, tous par défaut. Une liste vide,
`answer_groups = []`, ne répond à aucune.

`R` dans le popup des réglages, et `set answer-queries on|off`, activent ou
désactivent toutes les réponses pour cette session : off met la liste de côté,
on la rend (tous les groupes si elle était vide). Le fichier ne change pas.

Seules les données en direct reçoivent une réponse, et seulement tant que vous
êtes en mode terminal. Une requête dans une session restaurée ou un replay est
ancienne : elle ne s'adresse pas à ce maxicom, donc elle n'a pas de réponse.

### Les groupes {#the-groups}

Les requêtes sont réparties en cinq groupes, et `answer_groups` liste ceux
auxquels répondre, tous par défaut :

```toml
[terminal_mode]
answer_groups = ["status", "identity", "size", "modes", "focus"]
```

Les tableaux ci-dessous écrivent `ESC [` comme vous le verriez dans un dump
hexa : l'octet d'échappement (`0x1b`) puis `[`. Les programmes et les
spécifications l'appellent CSI, `ESC P` est DCS, et `ESC \` termine une réponse
DCS.

#### `status` {#status}

| Requête | Demande | maxicom répond |
| --- | --- | --- |
| `ESC [ 5 n` | Tu fonctionnes ? | `ESC [ 0 n` : prêt |
| `ESC [ 6 n` | Où est le curseur ? | `ESC [ row ; col R`, compté à partir de 1 en haut à gauche |
| `ESC [ ? 6 n` | La même chose, avec la page | `ESC [ ? row ; col ; 1 R` |
| `ESC [ ? 15 n` | Y a-t-il une imprimante ? | `ESC [ ? 13 n` : pas d'imprimante |

La requête du curseur est la plus importante. `resize` envoie le curseur dans le
coin en bas à droite et demande où il est arrivé, ce qui donne la taille (voir
[Shells série](#serial-shells)). Les shells et readline la posent aussi, pour
savoir où finit le prompt.

#### `identity` {#identity}

| Requête | Demande | maxicom répond |
| --- | --- | --- |
| `ESC [ c` | Quel type de terminal es-tu ? | `ESC [ ? 62 ; 22 c` : classe VT220, avec les couleurs ANSI |
| `ESC Z` | La même chose, dans sa forme VT100 | La même chose |
| `ESC [ > c` | Quel modèle et quelle version ? | `ESC [ > 0 ; 0 ; 0 c` : aucun modèle connu |
| `ESC [ = c` | Ton identifiant ? | `ESC P ! \| 00000000 ESC \` : un identifiant à zéro |
| `ESC [ > q` | Ton nom et ta version ? | `ESC P > \| maxicom <version> ESC \` |
| `ESC [ x` | Tes réglages de ligne ? | `ESC [ 2 ; 1 ; 1 ; 112 ; 112 ; 1 ; 0 x` : des valeurs fixes (8 bits, sans parité, 9600 baud) |
| ENQ, l'octet `0x05` | Qui es-tu ? | Le texte `enq_answer`, rien par défaut |

Tous les terminaux répondent à `ESC [ c`. Les programmes l'envoient donc en
dernier, après une requête qui peut rester sans réponse : si sa réponse arrive
en premier, ils savent que l'autre requête n'est pas prise en charge.

maxicom n'annonce pas de modèle dans `ESC [ > c`, car vim active des fonctions
xterm quand il y lit une version de xterm.

`enq_answer`, dans `[terminal_mode]`, donne le texte envoyé sur ENQ, que
d'autres terminaux appellent answerback. Il est vide par défaut, car `0x05`
apparaît aussi dans des données binaires.

#### `size` {#size}

| Requête | Demande | maxicom répond |
| --- | --- | --- |
| `ESC [ 18 t` | Zone de texte, en cellules ? | `ESC [ 8 ; rows ; cols t` |
| `ESC [ 19 t` | Écran, en cellules ? | `ESC [ 9 ; rows ; cols t`, la même taille |
| `ESC [ 14 t` | Zone de texte, en pixels ? | `ESC [ 4 ; height ; width t` |
| `ESC [ 16 t` | Une cellule, en pixels ? | `ESC [ 6 ; height ; width t` |
| `ESC [ 11 t` | La fenêtre est-elle réduite ? | `ESC [ 1 t` : non |
| `ESC [ ? 2048 h` | Donne-moi la taille, maintenant et à chaque changement | `ESC [ 48 ; rows ; cols ; height ; width t`, voir [Rapports de taille demandés par les programmes](#size-reports-from-programs) |

La taille est celle de l'écran émulé, là où ses lignes reviennent à la ligne
(voir [Taille de l'écran](#screen-size)), pas celle de votre fenêtre.

Les tailles en pixels n'ont une réponse que si votre propre terminal donne la
sienne en pixels. Les outils d'images s'en servent pour dimensionner leurs
images.

#### `modes` {#modes}

| Requête | Demande | maxicom répond |
| --- | --- | --- |
| `ESC [ ? mode $ p` | Ce mode est-il activé ? | `ESC [ ? mode ; state $ y` : `1` activé, `2` désactivé, `0` inconnu |
| `ESC [ mode $ p` | La même chose, pour un mode standard | `ESC [ mode ; 0 $ y` : inconnu |

Les modes que maxicom connaît :

| Mode | Rôle |
| --- | --- |
| `1` | Touches curseur en mode application |
| `7` | Autowrap : la réponse est `3`, toujours activé, voir [Le mode terminal revient toujours à la ligne](limits.md#terminal-mode-always-wraps) |
| `25` | Le curseur affiché |
| `47`, `1049` | L'alternate screen, celui où dessinent les programmes plein écran |
| `9`, `1000`, `1002`, `1003` | Rapports de souris : à l'appui, à l'appui et au relâchement, pendant un glissement, à chaque mouvement |
| `1005`, `1006` | Rapports de souris en UTF-8, au format SGR |
| `2004` | Bracketed paste |
| `2048` | [Rapports de taille](#size-reports-from-programs). Sa réponse fait partie du groupe `size`, pas de `modes`. |
| `1004` | Rapports de focus, voir [`focus`](#focus). Sa réponse fait partie du groupe `focus`, pas de `modes`. |

Des programmes comme neovim et fzf demandent avant d'utiliser un mode. Pour tout
autre mode, la réponse est `0`, qu'ils lisent comme « pas pris en charge ».

#### `focus` {#focus}

| Requête | Demande | maxicom répond |
| --- | --- | --- |
| `ESC [ ? 1004 h` | Dis-moi quand la fenêtre gagne ou perd le focus | `ESC [ I` quand elle le gagne, `ESC [ O` quand elle le perd, à partir du prochain changement |
| `ESC [ ? 1004 l` | Ne me le dis plus | Plus rien n'est envoyé |

vim, neovim et tmux activent ces rapports. neovim recharge les fichiers modifiés
pendant votre absence, et tmux transmet le focus à ses panneaux. La fenêtre est
celle de votre terminal : maxicom sait quand elle gagne ou perd le focus.

Les rapports ne sont envoyés qu'en direct, tant que vous êtes en mode terminal.
Un changement de focus pendant que vous êtes en mode ligne n'envoie rien, et
rien n'est envoyé quand vous revenez. Comme les rapports de taille, ils restent
actifs si le programme meurt sans les désactiver : `printf '\e[?1004l'` sur
l'appareil les arrête.

### Jamais de réponse {#never-answered}

| Requête | Pourquoi |
| --- | --- |
| Les couleurs : `ESC ] 10 ; ?`, `ESC ] 11 ; ?`, `ESC ] 12 ; ?`, `ESC ] 4 ; n ; ?`, et `ESC [ ? 996 n` (sombre ou clair ?) | maxicom dessine avec les couleurs de votre terminal et ne connaît pas leurs valeurs. vim et les autres gardent leur propre choix, clair ou sombre. |
| Le titre de la fenêtre : `ESC [ 20 t`, `ESC [ 21 t` | Sécurité : l'appareil pourrait donner un titre qui contient une commande, puis se la faire retaper |
| Le presse-papiers : `ESC ] 52 ; c ; ?` | Sécurité : l'appareil lirait votre presse-papiers |
| Déplacer ou redimensionner la fenêtre : `ESC [ 3 t`, `ESC [ 8 t`, `ESC [ 13 t` | Ce n'est pas à l'appareil de déplacer votre fenêtre |
| La valeur d'un réglage, une entrée terminfo : `ESC P $ q …`, `ESC P + q …` | Pas pris en charge |
| Des rapports de touches plus riches : `ESC [ ? u` (clavier kitty), `ESC [ ? 4 m` | Pas pris en charge |

### Quand désactiver les réponses {#when-to-turn-answers-off}

Une réponse est une entrée pour l'appareil, comme si vous l'aviez tapée. C'est
ce qu'un shell attend, mais tous les programmes d'une ligne série ne sont pas
des shells. Videz `answer_groups`, ou retirez-en un groupe, quand :

- l'appareil envoie des données binaires, où quelques octets peuvent se lire
  comme une requête ;
- le programme qui lit la ligne prend toute entrée pour une commande, comme un
  bootloader qui attend un upload.

### Ce que le terminal ne traite pas {#what-the-terminal-doesnt-handle}

En plus du texte, un appareil envoie des octets de contrôle et des séquences
d'échappement : déplacer le curseur, changer une couleur, effacer l'écran, poser
une question. maxicom en traite la plupart, mais pas tous : une séquence qu'il
ne connaît pas, un octet de contrôle qui n'a pas de sens à l'écran, ou des
données parasites venues d'un fichier binaire ou d'un mauvais baud rate. Ceux-là
sont ignorés, sans trace à l'écran.

Pour savoir quand cela arrive, listez les groupes à surveiller dans
`notify_unhandled` (dans `[terminal_mode]`). Une notification compte alors ce
qui est arrivé, par type, et continue de compter tant qu'elle est affichée :

```text
Unhandled: NUL ×9, CSI ?2027h ×3, OSC 52
```

La liste est vide par défaut, donc rien n'est compté : c'est un outil pour
comprendre pourquoi un programme de l'appareil s'affiche mal, ou ce que contient
un flux.

| Groupe | Ce qu'il compte | Noms dans la notification |
| --- | --- | --- |
| `controls` | Les octets de contrôle qui n'ont pas de sens à l'écran : NUL, SOH… (pas la tabulation, le backspace, le saut de ligne et les autres que maxicom exécute), DEL, et SO / SI, qui changent vers des jeux de caractères que maxicom n'a pas | `NUL`, `DEL`, `SO` |
| `c1` | Les caractères de contrôle 8 bits, U+0080 à U+009F | `C1 85` |
| `escape` | Les séquences d'échappement courtes que maxicom ne connaît pas | `ESC #3` |
| `csi` | Les plus longues (`ESC [ …`) : modes, styles, requêtes auxquelles maxicom ne répond pas | `CSI ?2027h` |
| `osc` | Les commandes système (`ESC ] …`), dont la requête du presse-papiers | `OSC 52` |
| `strings` | Les chaînes DCS, SOS, PM et APC : des réglages et des données pour d'autres terminaux | `DCS` |
| `shell` | Ce que les shells et programmes modernes envoient à tous les terminaux, sans danger quand c'est ignoré : le dossier en cours, les liens, les marques de prompt, le clignotement du curseur… | `OSC 7`, `CSI ?2026h` |

Chaque séquence est dans un seul groupe : `osc` ne compte pas OSC 7, c'est
`shell` qui le fait. Laissez `shell` de côté sauf si vous voulez les voir : un
shell moderne en envoie à chaque prompt.

#### Marqueurs à l'écran {#markers-on-the-screen}

La notification dit ce qui est arrivé, pas où. `mark_unhandled` (dans
`[terminal_mode]`) prend les mêmes groupes et met un marqueur dans la cellule où
chacun est arrivé :

```text
a␀b␡c◊d
```

C'est un NUL, un DEL, puis une séquence que maxicom ne connaît pas, entre les
lettres `a` à `d`. Un octet de contrôle reçoit son symbole, tout le reste un
losange :

| Non traité | Marqueur |
| --- | --- |
| Les octets de contrôle, `controls` | `␀` (NUL) à `␟` (US), `␡` pour DEL |
| Les autres groupes | `◊` |

Comme pour la notification, la liste est vide par défaut.

Un marqueur prend une cellule : ce qui le suit sur la ligne se décale d'une
colonne vers la droite. C'est sans importance pour un log ou un fichier affiché
avec `cat`. Un programme plein écran place son texte avec des mouvements du
curseur : avec les marqueurs, son écran est donc décalé d'une colonne là où il y
en a. Activez-les pour regarder, puis désactivez-les.

Un changement s'applique à ce qui suit ; les marqueurs déjà dessinés restent.
Une [session restaurée](capture.md#which-session-comes-back) retrouve ses
marqueurs. Une copie et une recherche de texte voient les marqueurs comme du
texte, alors que la [recherche d'octets](search.md#byte-search) du panneau des
octets bruts trouve les vrais octets. Certaines polices n'ont pas ces symboles
(Cascadia Mono les a) : votre terminal les prend alors dans une autre police.

Le mode ligne n'a pas de marqueurs : son mode d'affichage `raw` (`D` dans le
popup des réglages) écrit déjà chaque octet de contrôle et chaque séquence, voir
[Mode d'affichage](line-mode.md#display-mode).

#### Ce que contient chaque groupe {#what-each-group-holds}

Les listes ci-dessous sont complètes : tout ce qui n'y est pas est traité,
dessiné ou reçoit une réponse.

`controls`, chaque octet par son nom dans la notification :

| Octets | Noms |
| --- | --- |
| `00` à `04` | `NUL`, `SOH`, `STX`, `ETX`, `EOT` |
| `06` | `ACK` |
| `0E`, `0F` | `SO`, `SI` : passage à un second jeu de caractères, que maxicom n'a pas |
| `10` à `1A` | `DLE`, `DC1` (XON), `DC2`, `DC3` (XOFF), `DC4`, `NAK`, `SYN`, `ETB`, `CAN`, `EM`, `SUB` |
| `1C` à `1F` | `FS`, `GS`, `RS`, `US` |
| `7F` | `DEL` |

Jamais comptés : `05` ENQ (réponse avec `enq_answer`), `07` BEL, `08` BS, `09`
tabulation, `0A` LF, `0B` VT, `0C` FF, `0D` CR (tous exécutés), et `1B` ESC, qui
commence une séquence.

`c1` : tout U+0080 à U+009F, nommés `C1 80` à `C1 9F`. En UTF-8, aucun n'est
exécuté : les formes 8 bits de CSI (`C1 9B`), OSC (`C1 9D`) et DCS (`C1 90`) ne
commencent pas non plus une séquence. En `latin1`, les octets `80` à `9F` sont
les mêmes caractères.

`escape` : toutes les séquences `ESC`, sauf celles que maxicom exécute ou
auxquelles il répond :

| Traité | Effet |
| --- | --- |
| `ESC 7`, `ESC 8` | Sauver, restaurer le curseur |
| `ESC =`, `ESC >` | Pavé numérique en mode application, normal |
| `ESC M` | Curseur une ligne plus haut, avec défilement vers le bas tout en haut |
| `ESC c` | Réinitialiser le terminal |
| `ESC g` | Cloche visuelle |
| `ESC Z` | Réponse donnée, groupe `identity` |
| `ESC \` | Termine une chaîne, jamais compté |

Donc, par exemple : `ESC D`, `ESC E`, `ESC H` (index, ligne suivante, arrêt de
tabulation), `ESC ( 0` (caractères de dessin de lignes), `ESC # 8` (test de
l'écran). `ESC ( B` (retour à l'ASCII) est dans `shell`.

`csi` : toutes les séquences `ESC [`, sauf celles que maxicom exécute ou
auxquelles il répond :

| Traité | Effet |
| --- | --- |
| `A`, `B`, `C`, `D`, `E`, `F`, `G`, `H`, `f`, `d`, `` ` `` | Mouvements du curseur |
| `J`, `K`, `? J`, `? K` | Effacer l'écran, la ligne |
| `@`, `L`, `M`, `P`, `X` | Insérer, supprimer des caractères et des lignes |
| `S`, `T` | Défiler vers le haut, vers le bas |
| `b` | Répéter le dernier caractère |
| `r` | Zone de défilement |
| `m` | Styles : `0`, `1`, `2`, `3`, `4`, `7`, `22`, `23`, `24`, `27`, et les couleurs (`30`–`37`, `38`, `39`, `40`–`47`, `48`, `49`, `90`–`97`, `100`–`107`) |
| `8 ; rows ; cols t` | Demande de redimensionnement |
| `SP q` | Forme du curseur |
| `? h`, `? l` | Modes `1`, `6`, `9`, `25`, `47`, `1000`, `1002`, `1003`, `1005`, `1006`, `1049`, `2004` |
| | Les [requêtes auxquelles maxicom répond](#the-groups), et le mode `2048` |

Une séquence de style dont une partie est inconnue de maxicom compte en entier,
une fois par partie inconnue : `CSI 1;9m`, gras puis barré, applique le gras et
compte `CSI 1;9m` une fois pour le barré. D'autres que l'on voit souvent :
`CSI 5m` (clignotement), `CSI 4h` (mode insertion), `CSI ?7l` (autowrap
désactivé, voir [Le mode terminal revient toujours à la
ligne](limits.md#terminal-mode-always-wraps)).

`osc` : toutes les commandes `ESC ]` sauf `0`, `1`, `2` (le
[titre](#window-title)), `8` (les [liens](#links)) et les copies `52` (le
[presse-papiers](#copying-from-the-device)). Donc, par exemple : `OSC 4`, `10`,
`11`, `12` (couleurs), `OSC 52` qui demande votre presse-papiers, `OSC 104`,
`OSC 1337`. `7` et `133` sont dans `shell`.

`strings` : toutes, aucune n'est traitée : DCS (`ESC P` : requêtes de réglages,
requêtes terminfo, images sixel), SOS (`ESC X`), PM (`ESC ^`), APC (`ESC _` :
images kitty).

`shell`, toutes :

| Séquence | Rôle |
| --- | --- |
| `OSC 7` | Le dossier en cours |
| `OSC 133` | Marques de prompt |
| `CSI ? 2026 h`, `l` | Dessin synchronisé activé, désactivé |
| `CSI ? 12 h`, `l` | Clignotement du curseur activé, désactivé |
| `CSI ? 7 h` | Autowrap activé : il l'est toujours dans maxicom |
| `CSI 22 ; … t`, `CSI 23 ; … t` | Sauver, restaurer le titre de la fenêtre (vim) |
| `ESC ( B` | ASCII comme jeu de caractères : déjà utilisé |

Ce à quoi maxicom répond ou ce qu'il utilise compte comme traité : les [requêtes
auxquelles il répond](#the-groups), et le [titre, les copies et les
liens](#the-devices-title-clipboard-and-links) de l'appareil. Ce que maxicom
écrit lui-même à l'écran, comme le [local echo](#local-echo), et une [session
restaurée](capture.md#which-session-comes-back) ne sont jamais comptés.

Par exemple, pour tout voir sauf les séquences des shells :

```toml
[terminal_mode]
notify_unhandled = ["controls", "c1", "escape", "csi", "osc", "strings"]
```

`controls` et `strings` demandent un peu plus de travail à chaque lecture quand
`byte_trace` est désactivé. Les autres ne coûtent rien tant que rien n'arrive.

## Shells série {#serial-shells}

Avec ssh ou dans un terminal local, un shell apprend sa taille du terminal, et à
nouveau à chaque redimensionnement (`SIGWINCH`). Une ligne série ne transporte
que des octets. Le tty de l'appareil garde la taille fixée par son getty,
souvent `0 x 0` ou `24 x 80`, et n'entend jamais parler de votre fenêtre.

Résultat : les programmes coupent les longues lignes à la mauvaise colonne, et
ceux en plein écran (vim, less, top, menuconfig) dessinent à la mauvaise taille.

### Corriger la taille avec `resize` {#fixing-the-size-with-resize}

maxicom ne tape jamais de lui-même une commande dans l'appareil. C'est
l'appareil qui peut corriger sa propre taille, avec `resize` :

1. `resize` envoie le curseur dans le coin en bas à droite.
2. Il demande au terminal où est le curseur.
3. maxicom répond avec la taille de l'émulateur (là où ses lignes reviennent à
   la ligne, ce que décide `dimension_mode`).
4. `resize` donne cette taille au tty.

`resize` est fourni avec BusyBox, sur la plupart des cartes Linux embarquées, et
avec xterm (le paquet `xterm` ou `x11-utils` sur les distributions de bureau).
Il affiche aussi les affectations `COLUMNS` et `LINES` correspondantes :
`eval "$(resize)"` met donc aussi à jour les variables du shell en cours.
BusyBox ne les affiche que s'il est compilé avec `FEATURE_RESIZE_PRINT`.

### Le lancer automatiquement {#running-it-automatically}

Pour corriger la taille au login et après chaque commande, seulement sur les tty
série, ajoutez ceci au `~/.zshrc` de l'appareil :

```zsh
if [[ $TTY == /dev/tty(S|AMA|USB|ACM|mxc|GS)* ]] &&
   (( $+commands[resize] )); then
  _serial_resize() { eval "$(resize)" }
  precmd_functions+=(_serial_resize)
fi
```

Pour bash, dans `~/.bashrc`, utilisez `PROMPT_COMMAND='eval "$(resize)"'` sous
le même genre de test du `tty`.

Chaque lancement coûte un aller-retour sur la ligne, quelques octets dans chaque
sens. Sur un lien très lent, appelez `_serial_resize` une fois à la place de la
ligne `precmd_functions`, pour ne corriger la taille qu'au login.

### Rapports de taille demandés par les programmes {#size-reports-from-programs}

`resize` corrige la taille une fois, quand il se lance. Un programme qui reste
ouvert, comme un éditeur, en aurait besoin à nouveau après chaque
redimensionnement de votre fenêtre. Certains programmes l'évitent en demandant
au terminal d'envoyer la taille dans le flux d'octets lui-même, à chaque
changement. On appelle cela in-band size reports, ou mode 2048, du numéro du
mode de terminal que le programme active.

Voici comment cela se passe avec maxicom :

1. À son démarrage, le programme demande si le terminal prend en charge les
   rapports de taille (`ESC [ ? 2048 $ p`). maxicom répond que oui.
2. Le programme les active (`ESC [ ? 2048 h`).
3. maxicom envoie tout de suite la taille de l'écran émulé :
   `ESC [ 48 ; rows ; cols ; height ; width t`. La hauteur et la largeur sont en
   pixels, `0` quand votre propre terminal ne donne pas sa taille en pixels.
4. Chaque fois que l'écran émulé change de taille, maxicom envoie la nouvelle.
   Cela arrive quand vous redimensionnez la fenêtre (selon
   [`dimension_mode`](#dimension-mode)), ou quand vous réglez la taille avec
   `Ctrl-a W` ou `Ctrl-a E`. Le programme se redessine à la bonne taille, et
   rien n'est tapé sur l'appareil.
5. Quand le programme se termine, il désactive les rapports (`ESC [ ? 2048 l`).

Le programme apprend la taille, mais pas le tty de l'appareil : les rapports
vont au programme, pas à `stty`. De retour au shell, celui-ci a toujours la
taille d'avant : `resize` y reste donc utile.

#### Quels programmes s'en servent {#which-programs-use-it}

neovim 0.12 demande les rapports de taille à son démarrage. Il est toujours
ajusté à l'écran émulé : redimensionnez la fenêtre et il se redessine à la
nouvelle taille, sans rien avoir à taper.

La plupart des autres programmes ne les demandent pas. vim, tmux, les shells, et
des prompts comme starship lisent plutôt la taille du tty de l'appareil, qui sur
une ligne série n'est juste qu'après `resize` ou Alt-r. Avant cela, ils
dessinent pour la mauvaise taille : les longues lignes reviennent à la mauvaise
colonne, un prompt aligné à droite arrive au milieu de la ligne ou au-delà du
bord, et un écran dessiné plus large que la vue doit être parcouru avec
`Ctrl-a Left` / `Ctrl-a Right`.

Avec les deux types de programmes sur le même appareil, lancez donc `resize` (ou
[lancez-le automatiquement](#running-it-automatically)) pour le shell et son
prompt, et laissez neovim suivre la taille tout seul.

#### Les désactiver {#turning-it-off}

Les rapports de taille font partie du groupe `size` des
[réponses](#answering-the-devices-queries). Ils ne sont envoyés qu'en direct, en
mode terminal. Retirez `size` de `answer_groups`, ou désactivez les réponses :
maxicom ne dit alors plus qu'il les prend en charge, et les programmes ne les
activent pas.

#### Un programme qui ne les a pas désactivés {#a-program-that-didnt-turn-them-off}

Un programme qui plante laisse les rapports actifs, tout comme une carte qui
redémarre pendant que le programme tourne. Au changement de taille suivant, le
rapport arrive au prompt du shell comme si vous l'aviez tapé, et des caractères
étranges comme `[48;30;100;0;0t` apparaissent. Pour les arrêter, lancez ceci sur
l'appareil :

```sh
printf '\033[?2048l'
```

`reset` ne les arrête pas.

### Envoyer la taille à la main {#sending-the-size-by-hand}

Alt-r envoie `stty rows R cols C; export LINES=R COLUMNS=C` avec la taille de
l'émulateur, la même que celle obtenue par `resize`. En mode ligne, Alt-r
n'envoie que les colonnes.

Sans les réponses `size`, ou sur un appareil sans `resize`, la taille reste
fausse tant que vous n'avez pas appuyé sur Alt-r.
