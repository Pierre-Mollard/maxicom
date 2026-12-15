# Encodage et fins de ligne {#encoding-and-newlines}

Comment les octets reçus deviennent du texte, dans les deux modes.

Ces réglages ne changent que le texte. Le panneau des octets bruts, les
enregistrements bruts et les triggers reçoivent toujours les octets exactement
comme ils arrivent.

## Encodage du texte {#text-encoding}

`encoding`, dans `config.toml`, dit comment lire les octets reçus en caractères.

| Encodage | Pour |
| --- | --- |
| `utf8` (par défaut) | La plupart des appareils d'aujourd'hui |
| `ascii` | Du texte 7 bits seulement |
| `cp437` | Le jeu de caractères des PC IBM : vieux BIOS, DOS et écrans de bootloader dessinés avec des caractères de cadre |
| `latin1` | ISO-8859-1, le jeu 8 bits d'Europe de l'Ouest |

Pour en changer :

- `Ctrl-a O`, ou `O` dans le popup des réglages, passe de l'un à l'autre ;
- `encoding cp437` sur la [ligne de commande](command-line.md) en choisit un ;
- `-R cp437` le choisit au démarrage.

Un changement s'applique aux octets qui suivent, pas à ce qui est déjà à
l'écran. Un enregistrement garde l'encodage avec lequel il a été fait : son
replay le décode donc de la même façon.

### Octets qui ne sont pas du texte valide {#bytes-that-arent-valid-text}

Parfois, l'appareil envoie des octets qui ne forment pas un caractère dans cet
encodage : un fichier binaire affiché avec `cat`, un buffer non initialisé, un
mauvais baud rate. Ils s'affichent `�`, en mode ligne comme en mode terminal :
vous voyez ainsi que de mauvaises données sont arrivées.

- En `utf8`, un octet qui ne peut pas commencer un caractère, ou un caractère
  coupé, s'affiche comme un seul `�` : `F1 80` suivi de `A` donne un `�`, deux
  octets `80` isolés en donnent deux.
- En `ascii`, chaque octet à partir de `80` s'affiche `�`. Les octets en dessous
  de `80` sont lus comme en `utf8` : les séquences d'échappement et les couleurs
  marchent donc.
- En `latin1` et en `cp437`, chaque octet est un caractère : rien ne s'affiche
  `�`.

Un `�` vraiment envoyé par l'appareil (`EF BF BD` en `utf8`), comme un shell qui
renvoie un `�` collé, s'affiche aussi, dans les deux modes.

Une copie et une recherche donnent aussi le `�`. Le [panneau des octets
bruts](raw-side-panel.md), et une copie brute (`Y` en mode copie), montrent les
octets tels qu'ils ont été reçus, ici `F1 80`.

En mode terminal, un caractère encore incomplet à la fin de ce qui est arrivé
attend l'octet suivant, qui dit s'il est complet ou cassé.

[Caractères affichés autrement](drawn-characters.md) liste les autres caractères
que l'écran ne montre pas tels que reçus.

## Fins de ligne reçues {#received-newlines}

Les appareils ne finissent pas tous leurs lignes de la même façon. Un saut de
ligne est normalement CR LF : CR ramène le curseur à gauche, LF le descend.

### Des lignes en escalier {#lines-going-down-like-stairs}

L'appareil finit ses lignes avec LF seulement. En mode terminal, chaque ligne
commence là où la précédente s'est arrêtée.

Activez **add CR** (`add_cr`) : un LF seul est lu CR LF.

### Des lignes écrites les unes sur les autres {#lines-written-over-each-other}

L'appareil finit ses lignes avec CR seulement : chaque ligne écrase la
précédente, dans les deux modes.

Activez **add LF** (`add_lf`) : un CR seul est lu CR LF. En mode ligne, un CR
seul termine alors sa ligne au lieu de la recommencer. C'est le seul des deux
qui change quelque chose en mode ligne, où un LF termine déjà une ligne.

### Les activer {#turning-them-on}

| | Add CR | Add LF |
| --- | --- | --- |
| Touche | `Ctrl-a u` | `Ctrl-a a` |
| Popup des réglages | `U` | `A` |
| Ligne de commande | `set add-cr on\|off` | `set add-lf on\|off` |
| `config.toml` | `add_cr = true` | `add_lf = true` |

Les deux sont désactivés par défaut. Quand l'un est actif, la barre d'état
affiche `+CR` ou `+LF` ; un clic dessus le désactive.

Le CR LF de l'appareil reste un seul saut de ligne.

Ils s'appliquent aux octets qui suivent, dans les deux modes et dans les
enregistrements texte, y compris une session restaurée.

## Fins de ligne envoyées {#sent-newlines}

En mode terminal, Enter envoie CR, comme un terminal.

En mode ligne, Enter envoie le `tx_eol` de `[line_mode]` : `lf` (par défaut),
`cr` ou `crlf`. `N` (Line Enter) dans le popup des réglages passe de l'un à
l'autre. Voir [Mode ligne](line-mode.md#line-ending).
