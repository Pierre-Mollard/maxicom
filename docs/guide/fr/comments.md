# Commentaires {#comments}

Un commentaire est une note entre les lignes de l'historique, qui ne vient pas
de l'appareil. Écrivez-en un pour vous rappeler ce que veut dire une ligne, ou
laissez un [agent IA](mcp.md) vous dire ce qu'il a trouvé, juste sous la ligne
concernée.

![Deux commentaires en mode ligne : celui de l'utilisateur sous la ligne du reset, celui d'un agent sous le timeout I2C](../images/comments.png)

Les commentaires s'affichent dans les deux modes. En mode terminal, ils laissent
l'écran en direct comme l'appareil l'a dessiné, et s'affichent entre les rangées
quand vous remontez ou entrez en mode copie, voir [En mode
terminal](#in-terminal-mode).

## Ajouter un commentaire {#adding-a-comment}

`comment <text>` met un commentaire sous la dernière ligne reçue. Quand une
ligne est encore en train d'arriver, comme un prompt qui vous attend, le
commentaire va sous celle-là, et y reste une fois qu'elle est finie.

`comment-at <line> <text>` le met sous la ligne qui a ce numéro. Les numéros de
ligne sont ceux donnés par `history`, voir [Octets, lignes et
rangées](command-line.md#bytes-lines-and-rows).

```text
comment the board came up after the second reset
comment-at 42 "this timeout is the sensor not answering"
comment "memory test: PASS\nall 4 words checked"
```

Les mots d'un commentaire sont séparés par un seul espace ; les guillemets
gardent les espaces tels que tapés. `\n` commence une nouvelle ligne dans le
commentaire. Un commentaire contient 4096 octets au plus.

`comment-at` refuse une ligne sous laquelle il ne peut pas mettre de
commentaire :

| La ligne | Pourquoi |
| --- | --- |
| Plus ancienne que l'historique, ou pas encore là | Aucune ligne n'a ce numéro |
| Une ligne que vous avez envoyée | Elle ne contient aucun octet de l'appareil |
| Une ligne de séparation (d'une restauration, d'un replay) | Elle ne vient pas de l'appareil |
| Toutes, quand le mode ligne ne reçoit pas les octets | `dual_mode_buffering = "active_only"` en mode terminal |

### Qui écrit des commentaires {#who-writes-comments}

Tout ce qui lance des commandes peut en ajouter un :

- vous, sur la [ligne de commande](command-line.md) ou avec une [commande
  nommée](keybindings.md#named-commands) sur une touche ;
- un [trigger](triggers.md), pour montrer la ligne qui l'a déclenché ;
- un hook d'un [profil](profiles.md) ;
- un programme ou un agent avec l'[API](api.md), avec le niveau `control` de
  `[api]`, activé par défaut.

## Comment les commentaires s'affichent {#how-comments-show}

Un commentaire est sous sa ligne, sur ses propres rangées :

- une barre `┃` à gauche de chaque rangée, dans la couleur de son auteur ;
- le nom du programme ou du trigger avant le texte : `[claude]`. Vos propres
  commentaires n'ont pas de nom ;
- un fond à lui sur toute la largeur, pour ne jamais le confondre avec la sortie
  de l'appareil ;
- une rangée de marge au-dessus et en dessous, avec la barre et le fond, pour le
  détacher des lignes.

| Écrit par | Couleur de la barre |
| --- | --- |
| Vous | `main` de la palette (cyan) |
| Un trigger | `secondary` (jaune) |
| Un hook de profil | `ternary` (vert) |
| Un programme ou un agent | `api` (violet) |

Un long commentaire revient à la ligne dans la vue, ses rangées suivantes
alignées après le nom. Quand la vue change de largeur, les commentaires sont
redécoupés comme les lignes.

Sur la barre de défilement, chaque commentaire apparaît comme un `┃` à la place
de sa ligne dans tout l'historique, dans la couleur de son auteur, dans les deux
modes. La lettre d'une [marque](marks.md) le couvre quand ils partagent une
cellule. Les commentaires cachés n'y montrent rien, et `scrollbar = false` dans
[`[comments]`](#settings) ne désactive que ces repères.

### Ce qui voit les commentaires {#what-sees-comments}

Seulement la vue. Un commentaire n'est pas une ligne de l'historique : les
numéros de ligne, les marques, la recherche, le mode copie, la copie, le panneau
des octets bruts, les triggers, les courbes et les getters (`history`,
`partial-line`) ne voient que les lignes de l'appareil. Un trigger ne se
déclenche jamais sur le texte d'un commentaire, et le mode copie passe
par-dessus les commentaires.

## En mode terminal {#in-terminal-mode}

L'écran en direct reste exactement comme l'appareil l'a dessiné : un programme
plein écran ou le prompt ne bouge jamais. Une rangée qui a des commentaires
reçoit la barre `┃` dans la bordure gauche, dans la couleur de l'auteur du
premier : vous savez ainsi qu'il y a quelque chose à lire. Sans
[bordures](settings.md#borders), la barre va après l'heure et, sans timestamps
non plus, c'est le premier caractère de la rangée qui prend cette couleur en
fond.

![Le mode terminal en mode copie : votre commentaire sous la ligne du reset, celui d'un agent sous le timeout I2C](../images/comments-terminal.png)

Remontez, ou entrez en [mode copie](copy-mode-and-mouse.md), et les commentaires
s'affichent sous leurs rangées, comme en mode ligne : la barre, le nom, le fond,
la marge. Ils vont du bord gauche des timestamps au bord droit de la vue, et ne
se déplacent jamais sur le côté avec le texte.

Afficher les commentaires ne fait jamais sauter l'écran. Le premier pas vers le
haut, comme le mode copie tout en bas, garde chaque ligne là où l'écran en
direct l'a mise : quand l'écran n'est pas plein (après un `clear`, ou au
démarrage sous la session restaurée), les rangées d'un commentaire prennent les
rangées vides sous le prompt, et poussent vers le bas les lignes sous le
commentaire. Chaque pas suivant ajoute alors une ligne en haut, comme sans
commentaires. Quand il n'y a plus de rangée vide, la vue garde plutôt sa rangée
du bas en place : les rangées d'un commentaire poussent celles du dessus hors de
la vue, et chaque pas montre la rangée au-dessus, avec ses commentaires.

Un commentaire plus haut que la vue ne peut pas être parcouru : repliez-le. Le
haut de l'historique reste accessible, commentaires compris.

Un commentaire va sous la rangée du dernier caractère dessiné à son octet ou
avant lui. Son octet est le plus souvent la fin de sa ligne, qui ne dessine
rien : le commentaire va donc sous la dernière rangée de la ligne si elle est
coupée. Sous une ligne vide, il va sous la rangée du dessus.

En mode terminal, `comment` met un commentaire sous la dernière rangée reçue ;
`comment-at` prend les numéros de ligne du mode ligne, et `comment-row` les
numéros de rangée du terminal (voir [Pour les programmes et les
agents](#for-programs-and-agents)).

### Où le mode terminal ne peut pas en montrer {#where-terminal-mode-cant-show-one}

Le mode terminal place un commentaire avec la [trace des
octets](raw-side-panel.md#the-byte-trace), qui dit quelle cellule chaque octet a
dessinée. Un commentaire ne s'affiche pas en mode terminal, mais reste visible
en mode ligne et dans `comment-list`, dans ces cas :

| Cas | Pourquoi |
| --- | --- |
| `byte_trace` était désactivé à l'arrivée de son octet | Rien ne dit où l'octet a dessiné |
| Son octet a dessiné sur l'alternate screen | L'écran d'un programme plein écran n'a pas d'historique |
| Sa rangée a quitté la trace ou l'historique | La trace garde 16 séries par rangée d'historique, les plus anciennes partent d'abord |

Un programme qui redessine son écran (un effacement, des mouvements du curseur)
peut laisser un commentaire sous une rangée qui montre maintenant un autre
texte : les commentaires conviennent à une sortie qui défile, comme un shell, un
bootloader ou un log.

## Replier les commentaires {#collapsing-comments}

Un commentaire replié prend une rangée : le début de son texte, puis `…` et le
nombre de rangées cachées.

```text
┃ [claude] memory tests: PASS (4… (+2)
```

| Comment | Replie ou déplie |
| --- | --- |
| Un clic sur un commentaire | Ce commentaire |
| `z` en mode copie | Les commentaires de la ligne du curseur, dans les deux modes |
| `Z` en mode copie | Tous les commentaires |
| `comments collapse`, `comments expand`, `comments toggle` | Tous les commentaires |

`z`, `Z` et `comments toggle` les replient tous si l'un d'eux est déplié, et les
déplient tous sinon. Les commentaires repliés n'ont pas de marge entre eux.

## Cacher et effacer {#hiding-and-clearing}

`comments hide` cache tous les commentaires et `comments show` les ramène :
cachés, ils ne prennent pas de place et sont gardés. C'est le réglage
`show-comments` : `set show-comments off` fait donc la même chose, et `F` le
change dans le [popup des réglages](settings.md#the-settings-popup).

`comments clear` supprime tous les commentaires.

## Quand les commentaires disparaissent {#when-comments-go}

Un commentaire appartient à un octet envoyé par l'appareil, le dernier de sa
ligne. Il disparaît quand cet octet sort des octets gardés (`rx_bytes`, 48 Mo
par défaut). Si sa ligne quitte d'abord l'historique du mode ligne, le
commentaire ne s'affiche plus mais reste listé par `comment-list`.

Changer d'appareil ou lancer un replay commence un nouvel écran sans
commentaires ; arrêter le replay ramène l'écran de l'appareil avec ses
commentaires.

### Gardés avec la session {#kept-with-the-session}

La [sauvegarde de session](capture.md#the-files-of-a-session) garde les
commentaires de ses octets dans son fichier `.comments` : ils survivent donc à
maxicom. Le fichier est écrit quand les commentaires changent, au plus quatre
fois par seconde, et une dernière fois à la fin de la session : quand vous
quittez, changez d'appareil, ou quand une nouvelle session commence. Quand il
n'y a plus de commentaire, le fichier disparaît.

Seuls les commentaires sur les octets de la session elle-même sont gardés. Un
commentaire sur une ligne restaurée d'une session précédente s'affiche tant que
maxicom tourne, mais aucune session ne le garde.

### Restaurés et rejoués {#restored-and-replayed}

Une [restauration](capture.md#restore) ramène les commentaires de la partie de
la session qu'elle restaure, tels qu'ils étaient : le texte, l'auteur, et s'ils
étaient repliés.

Un [replay](capture.md#replay) montre chaque commentaire quand son octet est
joué : les commentaires arrivent donc avec la sortie qu'ils concernent. Rejouer
un groupe de sessions ramène les commentaires de chacune, et `replay-restart`
les ramène à nouveau depuis le début.

## Réglages {#settings}

Dans `[comments]` de [`config.toml`](settings.md#comments) :

| Réglage | Défaut | Effet |
| --- | --- | --- |
| `show` | `true` | Montre les commentaires ; cachés, ils sont gardés |
| `padding` | `true` | Une rangée au-dessus, entre et en dessous des commentaires d'une ligne |
| `bar` | `"inset"` | Où va la barre : `inset` à côté de la bordure gauche de l'historique, `border` dans la bordure, et le texte commence alors à la première colonne |
| `scrollbar` | `true` | Le `┃` de chaque commentaire sur la barre de défilement |

Le texte et le fond sont l'entrée [`ui.comment`](theme.md#ui) du thème ; la
barre et le nom prennent les couleurs de la palette données plus haut.

## Pour les programmes et les agents {#for-programs-and-agents}

`comment-list` donne tous les commentaires, dans l'ordre de leurs lignes :

| Champ | Contenu |
| --- | --- |
| `id` | Le numéro du commentaire |
| `offset` | La position de son octet, comme [`raw-since`](command-line.md#bytes-lines-and-rows) les compte |
| `line` | Le numéro de la ligne qui le contient, absent quand cette ligne a disparu |
| `row` | Le numéro de la rangée du terminal sous laquelle il s'affiche, absent quand le mode terminal ne peut pas le placer |
| `from` | `user`, `trigger`, `profile` ou `client` |
| `name` | Le nom du trigger, du hook ou du programme |
| `time` | Quand il a été écrit |
| `collapsed` | `true` s'il est replié |
| `text` | Son texte, avec ses sauts de ligne |

Un agent écrit des commentaires avec l'outil [MCP](mcp.md) `run`
(`comment-at 42 "the sensor stopped answering here"`) et les relit avec `query`
`comment-list`.

### Par rangée du terminal {#by-terminal-row}

`comment-row <row> <text>` commente une rangée du terminal par son numéro, celui
que donnent [`rows` et `rows-since`](command-line.md#bytes-lines-and-rows). Les
rangées de l'écran en direct sont numérotées à la suite de la dernière qui a
défilé : sa rangée du haut a le numéro suivant. C'est la façon de commenter une
rangée plus ancienne quand le mode ligne est désactivé
(`disabled_mode = "line"`), car `comment-at` prend les numéros du mode ligne.

Le commentaire va sur le dernier octet qui a dessiné sur la rangée : il
s'affiche donc sous cette rangée. Une rangée absente de la [trace des
octets](raw-side-panel.md#the-byte-trace), ou vide, est refusée.

## Commandes {#commands}

| Commande | Effet |
| --- | --- |
| `comment <text>` | Commente la dernière ligne reçue |
| `comment-at <line> <text>` | Commente une ligne par son numéro |
| `comment-row <row> <text>` | Commente une rangée du terminal par son numéro |
| `comments show\|hide` | Montre ou cache tous les commentaires |
| `comments collapse\|expand\|toggle` | Replie ou déplie tous les commentaires |
| `comments clear` | Supprime tous les commentaires |
| `comment-list` | Liste les commentaires |

Voir [Ligne de commande](command-line.md#comments).
