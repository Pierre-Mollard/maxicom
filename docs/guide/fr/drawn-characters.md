# Caractères affichés autrement {#characters-drawn-differently}

maxicom montre ce que l'appareil envoie, mais quelques types de caractères sont
dessinés autrement à l'écran. C'est toujours pour garder un écran juste :
dessinés tels quels, ces caractères ne montreraient rien, ou décaleraient le
reste de leur ligne en laissant des morceaux de vieux texte.

Seul l'écran change. Ce que maxicom garde est toujours ce qui a été reçu : une
copie, une recherche, les surlignages et les triggers, le [panneau des octets
bruts](raw-side-panel.md), les captures et les enregistrements ont tous les
vrais caractères. Une seule exception : les marqueurs de [ce que le terminal ne
traite pas](#what-the-terminal-doesnt-handle), qui sont écrits à l'écran comme
du texte.

| Reçu | Dessiné | Réglage |
| --- | --- | --- |
| [Octets qui ne sont pas du texte valide](#bytes-that-arent-valid-text) | `�` | aucun, voir [Encodage du texte](encoding-and-newlines.md#text-encoding) |
| [Caractères invisibles](#invisible-characters) | rien | `draw_zero_width` dans `[ui]` |
| [Caractères de largeur incertaine](#characters-of-uncertain-width) | un `▯` atténué | `draw_unsure_width` dans `[ui]` |
| [Un caractère large coupé par le bord](#a-wide-character-cut-by-the-edge) | un espace | aucun |
| [Ce que le terminal ne traite pas](#what-the-terminal-doesnt-handle) | rien, ou `␀`…`␡` et `◊` | `mark_unhandled` dans `[terminal_mode]` |

Cela vaut pour le mode ligne et le mode terminal, sauf le dernier, qui ne
concerne que le mode terminal. Les réglages sont désactivés par défaut, et les
sections suivantes disent pourquoi.

## Pourquoi l'écran peut se dérégler {#why-the-screen-can-go-wrong}

maxicom dessine son écran à l'intérieur de votre terminal (tmux, Ghostty,
WezTerm, Windows Terminal...), et tous deux comptent combien de colonnes prend
chaque caractère. Pour presque tous les caractères, ils sont d'accord. Quand ils
ne le sont pas, votre terminal place le caractère une colonne plus large ou plus
étroit que prévu par maxicom, et tout ce qui suit sur la ligne se décale
d'autant.

maxicom ne redessine que les parties de l'écran qui ont changé. Après un
défilement, la ligne décalée se mélange aux lignes dessinées par-dessus, et des
morceaux d'anciennes lignes restent à l'écran jusqu'à ce que toute la fenêtre
soit redessinée.

`Ctrl-a R` (ou `Ctrl-a Ctrl-l`, la commande `redraw`) efface votre terminal et
redessine chaque cellule, quel que soit le problème.

## Ce que cela ne corrige pas {#what-this-doesnt-fix}

Ces règles gardent le dessin de maxicom cohérent, mais maxicom n'est pas le seul
programme qui place les caractères que vous voyez. Plusieurs couches comptent
chacune les largeurs à leur façon :

- **Votre terminal** (WezTerm, Ghostty, Windows Terminal...), et sous Windows la
  couche console entre lui et WSL, chacun avec ses propres tables Unicode et sa
  version.
- **Un multiplexeur** comme tmux ou screen, qui garde sa propre copie de la
  fenêtre et la renvoie à votre terminal.
- **Les programmes de l'appareil** : un programme plein écran (l'éditeur de
  ligne d'un shell, `vim`, `top`) place aussi son texte selon sa propre idée des
  largeurs.

maxicom ne voit pas comment ces couches comptent : il ne peut donc pas corriger
un désaccord entre elles. Un fichier binaire affiché avec `cat` directement dans
votre terminal, sans maxicom, peut laisser le même désordre pour la même raison.
Les caractères ci-dessus sont ceux connus pour poser problème avec les
configurations courantes ; un terminal avec d'autres tables peut encore décaler
une ligne de temps en temps : `Ctrl-a R` remet l'écran en ordre.

## Octets qui ne sont pas du texte valide {#bytes-that-arent-valid-text}

Les octets qui ne forment pas un caractère dans l'`encoding` que vous utilisez,
comme un fichier binaire affiché avec `cat`, s'affichent `�`, un par caractère
cassé. Il n'y a pas de réglage : sans le `�`, on ne verrait rien du tout. La
façon de les compter est expliquée dans [Encodage du
texte](encoding-and-newlines.md#bytes-that-arent-valid-text).

## Caractères invisibles {#invisible-characters}

Certains caractères ne prennent pas de place à l'écran : le tiret conditionnel
(un endroit où un mot peut être coupé), l'espace de largeur nulle, le caractère
de liaison qui fait un seul emoji à partir de plusieurs (👨 + liaison + 👩), et le
sélecteur qui demande la version en couleurs d'un emoji (❤ + sélecteur). Les
terminaux ne sont pas d'accord sur le nombre de colonnes qu'ils prennent : l'un
dessine le tiret conditionnel dans sa propre colonne, un autre fait un seul
emoji de deux colonnes à partir d'un emoji composé.

maxicom ne les envoie donc pas à votre terminal. Un emoji avec un sélecteur
s'affiche dans sa version simple, suivi d'une colonne vide, un emoji composé
s'affiche comme ses parties côte à côte, et un tiret conditionnel ne s'affiche
pas.

### Les envoyer quand même {#sending-them-anyway}

Si votre terminal les compte comme maxicom, mettez `draw_zero_width = true` dans
`[ui]` pour voir les emoji comme ils ont été envoyés. Si une ligne se décale, ou
si un caractère reste après un effacement, c'est qu'il compte autrement :
désactivez-le.

## Caractères de largeur incertaine {#characters-of-uncertain-width}

Chaque terminal compte les largeurs avec sa propre table, faite à partir d'une
certaine version d'Unicode, et les tables ne sont pas d'accord sur tous les
caractères. maxicom dessine ceux sur lesquels elles diffèrent comme un `▯`
atténué, dans les mêmes colonnes : un seul pour un caractère étroit, `▯` et un
espace pour un caractère large.

Ce qui reçoit le `▯` :

- Les caractères ajoutés dans les dernières versions d'Unicode, que la plupart
  des terminaux ne connaissent pas encore et dessinent sur une colonne : les
  idéogrammes chinois les plus récents, les écritures sigillaire et jurchen.
- Les points de code sans caractère attribué. Ils viennent de données binaires
  ou d'un mauvais baud rate, rarement par intention.
- Quelques centaines de caractères plus anciens que les terminaux comptent
  différemment : des signes arabes et syriaques, environ 25 signes voyelles du
  tamoul, du kannada, du malayalam et du bengali, les trigrammes `☰`, les
  nombres cerclés sur carrés noirs.

Tout le reste est dessiné tel que reçu : accents, grec, cyrillique, hébreu,
chinois, japonais, coréen, emoji, caractères de cadre, symboles.

### Pourquoi garder ce marqueur {#why-keep-the-marker}

Sur un lien série, ces caractères viennent presque toujours de mauvaises
données : un fichier binaire, un buffer non initialisé, un baud rate qui ne
correspond pas. Sans le marqueur, un seul peut brouiller les lignes autour de
lui, et vous ne pouvez plus vous fier à ce que vous lisez jusqu'à ce que la
fenêtre soit redessinée. Avec lui, l'écran reste juste, et le `▯` vous dit que
quelque chose d'inhabituel est arrivé : le panneau des octets bruts en montre
les octets.

### Les dessiner tels que reçus {#drawing-them-as-received}

Si votre appareil envoie du texte dans une de ces écritures et que votre
terminal est assez récent pour la connaître, mettez `draw_unsure_width = true`
dans `[ui]` pour voir les vrais caractères. Si une ligne se décale, ou si des
morceaux d'anciennes lignes restent à l'écran après un défilement, votre
terminal compte autrement : désactivez-le.

## Ce que le terminal ne traite pas {#what-the-terminal-doesnt-handle}

Les octets de contrôle qui n'ont pas de sens à l'écran (NUL, DEL…) et les
séquences que maxicom ne connaît pas n'affichent rien, comme dans minicom. En
mode terminal, `mark_unhandled` peut mettre un marqueur là où chacun est
arrivé : `␀` pour un NUL, `◊` pour une séquence. Un marqueur prend une cellule
et décale le reste de la ligne, et une copie donne le marqueur, pas l'octet.
Voir [Marqueurs à l'écran](terminal-mode.md#markers-on-the-screen).

## Un caractère large coupé par le bord {#a-wide-character-cut-by-the-edge}

Un caractère large (chinois, japonais, coréen, la plupart des emoji) prend deux
colonnes. Quand la vue du mode terminal est déplacée sur le côté et qu'il tombe
sur la dernière colonne, seule sa première moitié tiendrait : il est dessiné
comme un espace au lieu de déborder sur la bordure. Déplacez la vue d'une
colonne de plus pour le voir.
