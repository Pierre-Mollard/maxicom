# Mode ligne {#line-mode}

Le mode ligne montre le texte reçu en lignes, l'une sous l'autre, et vous donne
une zone de saisie pour écrire une ligne avant de l'envoyer. Il convient aux
logs, aux commandes AT et à tout ce qui fonctionne ligne par ligne.

`Ctrl-a m` passe en mode ligne et en revient. Pour démarrer dans ce mode, mettez
`mode = "line"` dans `config.toml`.

![Le mode ligne : un log de boot avec des timestamps, et une ligne en cours d'écriture dans la zone de saisie](../images/line-mode.png)

Les captures du mode ligne de ce guide ont les [bordures](settings.md#borders),
que maxicom n'a pas au départ : les cadres séparent bien la zone de saisie du
log. Sans elles, la ligne de saisie est juste au-dessus de la barre d'état,
après le `>`.

## Envoyer une ligne {#sending-a-line}

Ce que vous tapez va dans la zone de saisie, en bas, pas vers l'appareil. Enter
envoie la ligne.

### Fin de ligne {#line-ending}

Enter ajoute `tx_eol` (dans `[line_mode]`) après la ligne :

| Valeur | Envoie |
| --- | --- |
| `lf` (par défaut) | LF |
| `cr` | CR |
| `crlf` | CR LF |

`N` (Line Enter) dans le popup des réglages passe de l'un à l'autre.

### Historique des envois {#sent-history}

Haut et Bas (ou Ctrl-p et Ctrl-n) parcourent les lignes que vous avez envoyées,
la plus récente d'abord. `send_history_size` (`1000` par défaut) dit combien en
garder. Cet historique ne dure que le temps de la session.

Cet historique est celui de maxicom. Celui d'un shell sur l'appareil n'est
accessible qu'en mode terminal, voir [Quand l'appareil est un
shell](#when-the-device-is-a-shell).

### Touches spéciales {#special-keys}

| Touche | Effet |
| --- | --- |
| `Ctrl-u` | Efface la ligne |
| `Ctrl-c` | Envoie tout de suite un octet Ctrl-c (`0x03`) à l'appareil |

### Local echo {#local-echo}

Beaucoup d'appareils renvoient ce qu'ils reçoivent : vous voyez donc votre ligne
revenir. Pour un appareil qui ne le fait pas, activez `local_echo` (`Ctrl-a e`,
désactivé par défaut) : les lignes que vous envoyez s'affichent aussi dans
l'historique.

## Modifier la ligne {#editing-the-line}

| Touche | Effet |
| --- | --- |
| Left / Right | Se déplacer d'un caractère |
| Home / End | Aller au début / à la fin |
| Ctrl-Left / Ctrl-Right, Alt-b / Alt-f | Se déplacer d'un mot |
| Ctrl-w | Supprimer le mot avant le curseur |
| Alt-d | Supprimer le mot après le curseur |
| Ctrl-k | Supprimer jusqu'à la fin |
| Ctrl-d, Del | Supprimer le caractère sous le curseur |

Une ligne plus longue que la zone y défile. `◀` et `▶` apparaissent aux bords
tant que du texte y est caché (`prompt_hidden_left` / `prompt_hidden_right`).

### Coller {#pasting}

Le collage de votre terminal, ou un clic droit sur la zone de saisie après une
copie dans maxicom, insère le texte dans la ligne.

Si le texte contient des sauts de ligne, chaque ligne complète est envoyée comme
si vous aviez appuyé sur Enter, et la dernière partie reste dans la zone.

### Touches vi {#vi-keys}

Esc met la zone de saisie en mode normal : le prompt passe de `>` (réglé par
`prompt_prefix`) à `<` (`prompt_vi_prefix`), et les touches déplacent le curseur
au lieu d'écrire. `i` revient à l'écriture.

| Touches | Effet |
| --- | --- |
| `h` `l` | Se déplacer d'un caractère |
| `w` `b` `e` | Se déplacer par mot |
| `W` `B` `E` | Se déplacer par mot, ponctuation comprise |
| `ge` `gE` | Fin du mot précédent |
| `0` `^` `gh` | Début de la ligne |
| `$` `gl` | Fin de la ligne |
| `i` `a` | Écrire avant / après le curseur |
| `I` `A` | Écrire au début / à la fin |
| `x` | Supprimer le caractère |
| `D` | Supprimer jusqu'à la fin |
| `C` | Supprimer jusqu'à la fin, puis écrire |

Les opérateurs `d` et `c` prennent un déplacement : `dw`, `cw`, `db`, `d$`,
`d0`, et `dd` / `cc` pour toute la ligne.

Ils prennent aussi un objet texte : `diw`, `daw`, `ci"`, `ci'`, `ci(`, `ci[`,
`ci{`. Avec `i`, l'objet est l'intérieur ; avec `a`, il comprend les
délimiteurs.

## Lire la sortie {#reading-the-output}

PageUp et PageDown font défiler l'historique sans le préfixe, comme la molette
et `Shift-PageUp` / `Shift-PageDown`. Voir
[Défilement](copy-mode-and-mouse.md#scrolling).

### Mode d'affichage {#display-mode}

`display_mode`, dans `[line_mode]`, dit comment montrer les lignes. `D` dans le
popup des réglages passe de l'un à l'autre.

| Mode | Montre |
| --- | --- |
| `pretty` (par défaut) | Le texte avec les couleurs de l'appareil, les autres séquences d'échappement cachées |
| `clean` | Le texte sans couleurs |
| `raw` | Les caractères de contrôle rendus visibles : `^[` pour ESC, `\r`, `\xNN` |
| `hex`, `octal`, `binary` | Chaque octet de la ligne, en nombres |

### Retour à la ligne {#wrapping}

`wrap_mode` décide de ce que deviennent les lignes plus larges que la vue.
`Ctrl-a w` passe de l'un à l'autre.

| Mode | Les lignes longues |
| --- | --- |
| `word` (par défaut) | Reviennent à la ligne sur un espace |
| `char` | Reviennent à la ligne au bord |
| `truncate` | Sont coupées ; vous faites un pan sur le côté pour les lire |

Pour le pan, utilisez `Ctrl-a Left` / `Ctrl-a Right`, ou les flèches de la barre
d'état. `Ctrl-a 0` revient au bord gauche, et `Ctrl-a $` va au bout de la ligne
la plus large.

`wrap_indent` dit où commence la suite d'une ligne coupée. `I` dans le popup des
réglages passe de l'un à l'autre.

| Valeur | La suite commence |
| --- | --- |
| `timestamp` (par défaut) | Sous le texte, après le timestamp |
| `prefix` | Juste après le repère de la ligne |
| `none` | Au bord gauche |

### Repères des lignes {#row-marks}

`prefix_place` met un repère sur chaque rangée, pour distinguer une ligne de la
suite d'une ligne coupée. `P` dans le popup des réglages passe de l'un à
l'autre.

- `border` (par défaut) met le repère dans la bordure gauche : `│` pour une
  ligne, `┆` pour la suite d'une ligne coupée, `╎` pour la ligne en train
  d'arriver. Avec les timestamps, la barre après l'heure joue le rôle de cette
  bordure. Sans [bordures](settings.md#borders) ni timestamps, les repères ont
  une colonne à eux, vide pour une ligne normale.
- `inset` écrit avant le texte les chaînes de `[line_mode.inset_prefix]` :
  `line = "> "`, `wrap = "  "`, `partial = "… "`.
- `none` ne met aucun repère.

### Timestamps {#timestamps}

`Ctrl-a t` montre l'heure d'arrivée de chaque ligne (`show_timestamps`).
`timestamp_format` règle le format, en syntaxe strftime, par défaut
`[%H:%M:%S%.3f]`. Le mode terminal partage ce réglage.

### Autres réglages {#other-settings}

| Réglage | Défaut | Effet |
| --- | --- | --- |
| `show_partial_rx` | `true` | Montre la ligne en train d'arriver au fur et à mesure, et permet au [mode copie](copy-mode-and-mouse.md#the-line-still-coming-in) d'y sélectionner du texte. Désactivé, une ligne s'affiche une fois finie. |
| `entry_spacing` | `0` | Rangées vides entre deux lignes |
| `history_size` | `250000` | Lignes gardées ; les plus anciennes sont supprimées. Lu au démarrage. Voir [Taille de l'historique](#history-size). |
| `unfocused_cursor_glyph` | `█` | Le curseur dessiné quand la zone de saisie n'a pas le focus |
| `shell_hint` | `true` | Vous dit une fois que l'appareil ressemble à un shell, voir [L'indice de shell](#the-shell-hint) |

## Taille de l'historique {#history-size}

Le mode ligne garde plus que le [mode terminal](terminal-mode.md#scrollback),
car une ligne coûte bien moins qu'une rangée de la grille du terminal. La
mémoire n'est utilisée qu'au fur et à mesure que l'historique se remplit.

Avec le `dual_mode_buffering` par défaut, les deux modes reçoivent tout. Un
historique plein de 250 000 lignes d'environ 80 caractères prend alors à peu
près 325 Mo, en plus du scrollback du terminal ; avec les deux pleins à 80
colonnes, maxicom utilisait environ 575 Mo. Chaque ligne coûte plus que son
texte, car la mémoire des deux modes s'entremêle. Avec
`dual_mode_buffering = "active_only"`, le même historique prend environ 40 Mo.

Baissez `history_size` si vous manquez de mémoire.

### Compter les rangées {#counting-the-rows}

La barre de défilement doit savoir combien de rangées prend tout l'historique.
Le mode ligne les compte à son premier affichage, et à nouveau quand la
disposition des lignes change : redimensionnement, panneau latéral, timestamps,
mode d'affichage ou de retour à la ligne. Une ligne de texte ASCII simple qui
tient sur une rangée est comptée aussitôt, même avec des couleurs : un
historique plein de telles lignes prend quelques millisecondes. Les autres
(accents, symboles, lignes coupées) sont mesurées une par une, environ 2 µs
chacune.

Quand cela dure plus d'une image, le compte continue sur les images suivantes,
et une petite boîte en haut à gauche le dit :

```text
┌──────────────────┐
│ ⠹ Counting lines │
└──────────────────┘
```

Pendant ce temps, l'historique s'affiche et défile ; seule la barre de
défilement manque jusqu'à la fin du compte, puis la boîte disparaît.

## Quand l'appareil est un shell {#when-the-device-is-a-shell}

Un shell sur l'appareil (bash, busybox, une console embarquée) gère lui-même sa
ligne : il garde son propre historique, complète les mots avec Tab et redessine
la ligne pendant que vous tapez. Cela ne marche qu'en mode terminal, où chaque
touche part vers l'appareil dès que vous appuyez.

Le mode ligne envoie des lignes entières. Haut et Bas parcourent l'historique de
maxicom, pas celui du shell, et Tab ne fait rien. Le mode ligne n'imite jamais
l'historique du shell : le shell répond à la touche Up en redessinant sa ligne,
et la ligne serait alors envoyée deux fois.

### L'indice de shell {#the-shell-hint}

maxicom surveille dans ce que l'appareil envoie les signes d'un shell. Quand il
en voit un, une notification vous dit que `Ctrl-a m` passe en mode terminal, une
seule fois par lien.

| Signe | Qui l'envoie | L'indice apparaît |
| --- | --- | --- |
| Une requête de terminal, comme `ESC [ 5 n` | Les consoles embarquées qui cherchent un terminal, certains busybox, les systemd récents, les programmes plein écran | Tout de suite |
| Bracketed paste activé (`ESC [ ? 2004 h`) | bash 5.1 et suivants, zsh, fish, à chaque prompt | Quand vous appuyez sur Up ou Down |
| Marques de prompt (OSC 133) | Les shells configurés pour | Quand vous appuyez sur Up ou Down |
| Aucun | | Quand vous appuyez sur Tab |

Une requête montre l'indice tout de suite, car le mode ligne n'y répond pas. Une
console qui pose la question au démarrage et n'obtient pas de réponse peut
couper son édition de ligne et son historique jusqu'à son redémarrage : passez
en mode terminal, puis redémarrez l'appareil.

Tab n'a besoin d'aucun signe : il ne fait rien en mode ligne, donc appuyer
dessus veut dire que vous attendez une complétion de l'appareil.

Certains shells n'envoient aucun de ces signes, comme U-Boot, le REPL de
MicroPython ou un prompt de login. Pour eux, seul Tab fait apparaître l'indice.

L'indice n'apparaît pas :

- avec `shell_hint = false` dans `[line_mode]` ;
- avec `disabled_mode = "terminal"`, car il n'y a pas d'autre mode où aller ;
- pendant un replay.

C'est le mode terminal qui lit ces signes. Il reçoit tout avec le réglage par
défaut `dual_mode_buffering = "always_both"`. Avec `"active_only"`, le mode
ligne n'en voit aucun, et seul Tab fait apparaître l'indice.

### Démarrer en mode terminal {#starting-in-terminal-mode}

Pour un appareil qui a toujours un shell, faites démarrer son lien en mode
terminal avec un [profil](profiles.md#running-commands) :

```toml
on_load = "mode terminal"
```

## Donner la largeur à l'appareil {#telling-the-device-the-width}

Alt-r envoie `stty cols C; export COLUMNS=C`, avec la largeur de l'historique :
un shell sur l'appareil revient alors à la ligne au même endroit que le mode
ligne. Voir [Shells série](terminal-mode.md#serial-shells).

## Voir aussi {#see-also}

Comment les fins de ligne reçues et l'encodage du texte sont traités, dans les
deux modes : [Encodage et fins de ligne](encoding-and-newlines.md). Les
caractères affichés autrement qu'ils n'ont été reçus, comme un `▯` atténué pour
celui dont les terminaux n'ont pas tous la même largeur, dans les deux modes
aussi : [Caractères affichés autrement](drawn-characters.md).
