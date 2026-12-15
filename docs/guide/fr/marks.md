# Marques {#marks}

Une marque est une lettre, de `a` à `z`, posée sur une ligne de l'historique
pour y revenir plus tard, comme les marques de vi. Marquez le moment où une
carte redémarre, le début d'un test, une erreur, puis revenez-y de n'importe où
dans l'historique.

Chaque mode garde ses propres marques : celles du mode ligne sont sur les lignes
du mode ligne, celles du mode terminal sur les rangées du terminal.

## Poser une marque {#adding-a-mark}

Appuyez sur `Ctrl-a ,`, puis sur une lettre. Pendant que maxicom attend la
lettre, le badge du mode, dans la barre d'état, affiche `MARK` en vert. Enter
prend la première lettre libre ; toute autre touche annule. Une lettre déjà
utilisée se déplace sur la nouvelle ligne.

La marque va sur la ligne que vous regardez :

| Où vous êtes | La marque va sur |
| --- | --- |
| La vue en direct | La dernière ligne reçue ; en mode terminal, la rangée du curseur |
| Plus haut dans l'historique | La ligne au milieu de la vue |
| Le mode copie | La ligne du curseur |

À la souris, remontez dans l'historique ou entrez en mode copie, puis faites un
clic droit sur une ligne et choisissez Add mark : la ligne est marquée avec la
première lettre libre.

Une notification dit quelle lettre a été posée.

## Aller à une marque {#going-to-a-mark}

`Ctrl-a '` ouvre le [popup des marques](#the-marks-popup), où une lettre saute à
sa marque. `Ctrl-a (` et `Ctrl-a )` sautent à la marque au-dessus et en dessous
du milieu de la vue.

Hors du mode copie, un saut ne fait que défiler : la ligne de la marque arrive
au milieu de la vue, et ce que vous tapez va toujours vers l'appareil. En mode
copie, le curseur va au début de la ligne ; la vue ne bouge que si la ligne est
hors de l'écran. Dans les deux cas, la ligne clignote un instant, pour que vous
voyiez où vous êtes arrivé.

## Le popup des marques {#the-marks-popup}

Le popup liste les marques dans l'ordre de l'historique, une par ligne : la
lettre, l'heure d'arrivée de la ligne, et la ligne dans ses couleurs. Une marque
posée par un programme avec l'[API](api.md) a sa lettre dans une autre couleur
et le nom du programme avant la ligne : `c  10:42:17  py: login:`.

En plus des [touches des popups](popups.md) :

| Touche | Effet |
| --- | --- |
| Une lettre | Saute tout de suite à cette marque, même `q`, `j` et `k` |
| Enter | Saute à la marque sélectionnée |
| Delete | Retire la marque sélectionnée ; le popup reste ouvert |
| Esc | Ferme le popup |

Un clic sélectionne une ligne, un clic sur la ligne sélectionnée y saute. Les
boutons Jump et Remove, dans la bordure du bas, font comme Enter et Delete.

Le menu du clic droit a une entrée Marks… tant qu'il y a des marques, dans
toutes les vues.

## En mode copie {#in-copy-mode}

Les mêmes touches marchent en mode copie, sans le préfixe : `,` marque la ligne
du curseur, `'` ouvre le popup, `(` et `)` amènent le curseur à la marque
au-dessus et en dessous.

## Comment les marques s'affichent {#how-marks-show}

La lettre d'une marque remplace la colonne qui repère les rangées de
l'historique, sur la première rangée visible de la ligne : la barre après le
timestamp, sinon le préfixe de la ligne, sinon la bordure gauche. Sans
[bordures](settings.md#borders), le mode ligne garde une colonne pour elle, sauf
si `prefix_place` vaut `none`.

Le mode terminal ne garde pas de colonne, pour laisser toute la largeur de la
fenêtre à l'appareil : sans bordures ni timestamps, c'est le premier caractère
de la rangée marquée qui prend la couleur de la marque en fond. Un programme
plein écran n'est pas marqué ainsi. Le texte n'est jamais caché.

La barre de défilement montre la lettre de chaque marque à sa place dans tout
l'historique : les marques lointaines sont donc faciles à trouver. Sur le
curseur de la barre, la lettre a la couleur de ce curseur en fond.

Une marque posée par un client de l'[API](api.md), un script ou un agent, prend
la couleur [`api`](theme.md#palette) de la palette (violet) : sa lettre, son
repère sur la barre de défilement et le clignotement quand on y saute. Vous
distinguez ainsi ses marques des vôtres. Une marque que vous reposez sur la même
lettre devient la vôtre.

Chaque partie peut être désactivée dans [`[ui.marks]`](settings.md#uimarks), et
leurs couleurs sont dans la section [`[ui]`](theme.md#ui) du thème : `mark`,
`scrollbar_mark` et `flash`.

## Quand les marques disparaissent {#when-marks-go}

Quand les lignes les plus anciennes sortent de l'historique, parce qu'il est
plein, leurs marques partent avec elles. Effacer l'historique (`Ctrl-a C`) les
retire toutes ; effacer la vue (`Ctrl-a c`) les garde. Les marques durent tant
que maxicom tourne : elles ne sont pas sauvegardées.

## Commandes {#commands}

| Commande | Effet |
| --- | --- |
| `mark [letter]` | Marque la ligne comme `Ctrl-a ,` ; sans lettre, l'attend |
| `jump-mark [letter]` | Saute à une marque sans le popup ; sans lettre, l'attend |
| `delete-mark <letter>` | Retire une marque |
| `marks` | Ouvre le popup des marques |
| `prev-mark` / `next-mark` | Saute à la marque au-dessus / en dessous |

Mettez-les sur une touche comme toute commande : `jump-mark a` sur une touche
saute directement à `a`. Voir [Ligne de commande](command-line.md#marks) et
[Raccourcis clavier](keybindings.md).
