# Thème {#theme}

`theme.toml` contient toutes les couleurs de l'interface de maxicom. Il est dans
le dossier de configuration, ou là où `theme_path`, dans `config.toml`,
l'indique. `Ctrl-a r` applique un changement.

Le thème ne colore pas la sortie de l'appareil :

- les couleurs de l'appareil, en mode terminal et dans l'affichage `pretty` du
  mode ligne, viennent de l'appareil et de la palette de votre terminal ;
- les [surlignages](highlights.md) ajoutent des couleurs à des mots du texte
  reçu.

## Écrire une entrée {#writing-an-entry}

Une entrée est soit une couleur, qui donne la couleur du texte, soit une table
de champs de style :

```toml
[popup]
border = "LightBlue"      # une couleur seule

[ui.selection]            # une table
fg = "Black"
bg = "#FFB86C"
```

| Champ | Accepte |
| --- | --- |
| `fg`, `bg`, `underline_color` | Une couleur |
| `bold`, `dim`, `italic`, `underlined`, `slow_blink`, `rapid_blink`, `reversed`, `hidden`, `crossed` | `true` ou `false` |

C'est votre terminal qui dessine les styles, et tous ne les connaissent pas
tous : le clignotement est souvent désactivé ou absent, surtout `rapid_blink`,
et le texte s'affiche alors sans lui.

Quelques entrées n'acceptent qu'une couleur, pas une table : celles de
`[palette]`, `[raw_inspector]` et `[session_browser]`, et les couleurs de flash
du terminal.

Une entrée absente prend sa valeur par défaut. Une valeur illisible empêche le
fichier de se charger : maxicom ne démarre pas, et un rechargement garde le
thème en cours.

## Couleurs {#colors}

| Écrivez | Pour |
| --- | --- |
| `Black`, `Red`, `Green`, `Yellow`, `Blue`, `Magenta`, `Cyan`, `Gray`, `DarkGray`, `LightRed`, `LightGreen`, `LightYellow`, `LightBlue`, `LightMagenta`, `LightCyan`, `White` | Les 16 couleurs du terminal ; la palette de votre terminal décide de leur aspect |
| `Reset` | La couleur par défaut du terminal |
| `"#RRGGBB"` | Une couleur exacte |
| `"75"` | Un numéro de la palette 256 couleurs, comme texte |

## Entrées {#entries}

### `[palette]` {#palette}

Les couleurs de base, à partir desquelles le reste est construit. La [barre
d'état](status-bar.md) utilise aussi ces noms (`main`, `secondary`...).

| Entrée | Défaut | |
| --- | --- | --- |
| `main` | `Cyan` | La couleur principale (`primary` dans la barre d'état) : le badge du mode |
| `secondary` | `Yellow` | La deuxième : ce qui tourne ou est activé (une courbe, mash, un fichier envoyé, un replay, `+CR`), les boutons `?` et `≡` |
| `ternary` | `Green` | Une troisième |
| `text` | `White` | Le texte |
| `text_muted` | `#8C929E` | Le texte secondaire : séparateurs, compteurs, l'heure de la barre d'état |
| `text_warn` | `Red` | Les alertes (`warn`) : `● REC`, du texte coupé |
| `text_good` | `Green` | Les bons états |
| `unselected` | `White` | Les éléments non sélectionnés |
| `api` | `#B48CFF` | Ce que font les clients de l'[API](api.md) : le bloc `API` de la barre d'état et l'animation du badge du mode, la bordure des notifications de l'API, les comètes autour des cadres de l'historique et de la saisie quand l'un est au travail, les marques qu'ils posent (leur lettre, leur repère sur la barre de défilement, leur flash et leur ligne dans le popup des marques). Gardez une couleur `#RRGGBB` : les traînées de l'animation et des comètes ne s'estompent qu'entre des couleurs RGB (pendant les comètes, tout le cadre prend `api` sur le fond de la barre d'état) |
| `links` | 8 numéros | Les couleurs données aux liens, une par port et la même à chaque lancement (`link` de la barre d'état, liste des sessions, répertoire), sauf si un [lien enregistré](saved-links.md#its-color) a la sienne |

### `[ui]` {#ui}

| Entrée | Défaut | |
| --- | --- | --- |
| `background` | `Reset` sur `Reset` | Le fond de l'application |
| `border_panel` / `border_panel_focused` | `DarkGray` / `Cyan` | La bordure d'un cadre, celle du cadre actif |
| `border_app_unfocused` | `DarkGray` | Les bordures quand la fenêtre n'a pas le focus |
| `cursor_unfocused` | `DarkGray` | Le curseur quand la fenêtre n'a pas le focus |
| `cursor_ghost` | `White` sur `#4A4A5A` | La place du curseur de copie dans l'autre panneau |
| `cursor_ghost_old` | `Gray` sur `#2C2C36` | En mode terminal, le fantôme du curseur de copie dans l'autre panneau quand quelque chose a été écrit par-dessus : les anciens octets de sa cellule, la cellule que son octet ne montre plus, voir [La trace des octets](raw-side-panel.md#the-byte-trace) |
| `selection` / `selection_raw` | noir sur `Magenta` / sur `Red` | La sélection du mode copie, dans le texte / dans le panneau des octets bruts |
| `selection_ghost` / `selection_raw_ghost` | `White` sur `#5F3A5F` / sur `#5F3434` | La même sélection dans le panneau sans curseur |
| `hover` | inversé | Ce qui est sous la souris ; une touche affichée en aide (popups, barre de recherche) s'allume plutôt comme un bouton, rempli avec la couleur `secondary` de la palette |
| `status_bar` | `White` sur `#2D2F38` | Le texte de la barre d'état ; son fond remplit la disposition `band`, celle par défaut |
| `scrollbar_thumb` / `scrollbar_track` | `DarkGray` / `#303038` | La barre de défilement |
| `flash` | `DarkGray` sur `White` | Le flash d'une capture d'écran, et celui de la ligne d'une marque après un saut |
| `mark` / `scrollbar_mark` | `Yellow` gras / `Yellow` | La lettre d'une marque dans la colonne gauche de l'historique / sur la barre de défilement |
| `comment` | `#9aa0ac` sur `#252730` | Le texte d'un [commentaire](comments.md) et le fond de ses rangées ; sa barre et son nom prennent la couleur de son auteur |

Les couleurs de sélection vont avec le badge du mode copie : magenta dans le
texte, rouge quand le curseur est dans le panneau des octets bruts. Le panneau
sans curseur montre la sélection dans son style `_ghost`, et le fantôme du
curseur sur une cellule sélectionnée mélange son fond avec celui de la sélection
quand les deux sont des couleurs RGB, voir
[Couleurs](copy-mode-and-mouse.md#colors).

### `[line_mode]` {#line_mode}

| Entrée | Défaut | |
| --- | --- | --- |
| `line_prefix`, `line_indent_prefix`, `line_partial_prefix` | `DarkGray` | Les repères : une ligne, la suite d'une ligne coupée, la ligne en train d'arriver |
| `timestamp` | `Yellow` | Les heures |
| `prompt` / `history` | fond `Reset` | La zone de saisie, l'historique |

### `[terminal]` {#terminal}

| Entrée | Défaut | |
| --- | --- | --- |
| `term_inside` / `term_outside` | `Reset` / `DarkGray` | L'écran émulé, la vue autour (`empty_fill_char`) |
| `timestamp` | `Yellow` | La colonne des heures |
| `timestamp_del` | `DarkGray` | Le `│` après la colonne des heures, comme `line_prefix` en mode ligne |
| `link` | souligné | Le texte d'un [lien](terminal-mode.md#links) dessiné par l'appareil |

### `[search]` {#search}

Voir [Recherche](search.md).

| Entrée | Défaut | |
| --- | --- | --- |
| `search_match` | noir sur `Yellow` | Les résultats |
| `search_match_active` | noir sur `#FF8C00` | Le résultat en cours |
| `search_indicator` | noir sur `LightBlue`, gras | Le badge `SRCH` de la barre d'état, pendant que vous tapez une recherche |

### `[raw_inspector]` {#raw_inspector}

Les types d'octets du [panneau des octets bruts](raw-side-panel.md#byte-colors),
utilisés aussi par les affichages Hex, Octal et Binary du mode ligne. `byte_any`
est le texte de l'affichage Raw du mode ligne.

| Entrée | Défaut |
| --- | --- |
| `byte_any` | `White` |
| `byte_ascii` | `White` |
| `byte_text` | `LightBlue` |
| `byte_invalid` | `LightRed` |
| `byte_whitespace` | `Yellow` |
| `byte_escape` | `LightMagenta` |
| `byte_null` | `DarkGray` |
| `byte_control` | `Gray` |

### `[popup]` {#popup}

| Entrée | Défaut |
| --- | --- |
| `border` | `Cyan` |
| `background` | `White` sur `Reset` |
| `title` | `Cyan`, gras |

### `[notification]` {#notification}

| Entrée | Défaut | |
| --- | --- | --- |
| `border` | `DarkGray` | Le cadre |
| `info` | `White` | |
| `success` | `Green` | |
| `warn` | `Yellow` | |
| `error` | `Red` | |

### `[command_line]` {#command_line}

| Entrée | |
| --- | --- |
| `border` | Le cadre du popup et de la liste de complétion (`LightGreen` par défaut) |
| `prompt` | Le `:` |
| `text` | Le texte tapé |
| `selected` | La complétion choisie dans la liste |

### `[session_browser]` {#session_browser}

Les couleurs de la [liste des sessions](capture.md#session-browser), dans
l'esprit de `lsd -l`. Les dates et les tailles sont par défaut des numéros de la
palette 256 couleurs, les repères en cours et restauré sont `Cyan`.

| Entrées | Couleur |
| --- | --- |
| `date_hour`, `date_day`, `date_week`, `date_month`, `date_older` | La date, qui pâlit avec l'âge de la dernière écriture |
| `size_empty`, `size_small`, `size_medium`, `size_large`, `size_huge`, `size_giant` | La taille, de plus en plus chaude : `size_empty` pour une session vide, puis des paliers à 100 Kio, 1 Mio, 100 Mio et 1 Gio |
| `mark_running`, `mark_restored`, `mark_no_meta` | Les repères : `●`, `○` et `?` |
