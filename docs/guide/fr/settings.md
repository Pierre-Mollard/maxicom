# Réglages {#settings}

## Les fichiers {#the-files}

La configuration de maxicom est répartie dans quelques fichiers TOML, tous dans
le dossier de configuration : `~/.config/maxicom/` sous Linux, voir
[Installation](install.md#where-its-files-are) pour les autres systèmes.

| Fichier | Contient | Chapitre |
| --- | --- | --- |
| `config.toml` | Les réglages | Ce chapitre |
| `keymap.toml` | Les touches | [Raccourcis clavier](keybindings.md) |
| `theme.toml` | Les couleurs | [Thème](theme.md) |
| `highlights.toml` | Les mots colorés dans le texte reçu | [Surlignages](highlights.md) |
| `triggers.toml` | Les réponses aux prompts de boot | [Triggers](triggers.md) |
| `links.toml` | Les liens enregistrés, dès qu'il y en a un | [Liens enregistrés](saved-links.md) |
| `plots.toml` | Les nombres des lignes reçues à mettre en courbes | [Courbes](plots.md) |

`theme_path`, `keybindings_path`, `highlights_path`, `triggers_path`,
`links_path` et `plots_path`, dans `config.toml`, mettent un fichier ailleurs.
`~` est votre dossier personnel.

### Un autre fichier de réglages {#another-settings-file}

`maxicom --config <file>` lit les réglages dans ce fichier à la place de
`config.toml`, pour cette exécution. C'est pratique pour avoir une configuration
par carte ou par usage : un fichier pour une carte à 115200 avec les triggers
armés, un autre pour des logs en mode ligne.

```bash
maxicom --config ~/maxicom/board.toml
```

Les autres fichiers viennent toujours du dossier de configuration, sauf si les
réglages `*_path` de ce fichier les mettent ailleurs : un fichier de réglages
peut donc apporter son propre thème ou ses touches. Si le fichier n'existe pas
encore, il est créé avec les valeurs par défaut, prêt à modifier. `Ctrl-a r`
recharge le même fichier, et le popup des réglages le montre à côté du dossier
de configuration.

### Valeurs par défaut {#defaults}

Au premier démarrage, maxicom écrit chaque fichier avec ses valeurs par défaut,
sauf `links.toml`, créé au premier enregistrement.

Les fichiers restent courts : un en-tête, un lien vers le guide au-dessus de
chaque section et, en fin de ligne, les valeurs que la clé accepte.

```toml
# https://pierre-mollard.github.io/maxicom/links.html#default-link
[link]
device = ""
baud = 115200
bits = 8 # 5 to 8
parity = "none" # values: none, even, odd
stop_bits = 1 # 1 or 2
flow = "none" # values: none, rtscts, xonxoff
dtr = "keep" # values: keep, on, off
rts = "keep" # values: keep, on, off
```

Un réglage absent d'un fichier prend sa valeur par défaut : un fichier peut donc
ne contenir que ce que vous changez. Supprimer un fichier ramène ses valeurs par
défaut au prochain démarrage.

### Mettre les fichiers à jour {#updating-the-files}

Vos fichiers gardent leur contenu quand vous installez une nouvelle version. Ses
nouveaux réglages marchent quand même, avec leurs valeurs par défaut, mais ils
ne sont pas listés dans vos fichiers, et une nouvelle touche par défaut n'arrive
pas dans un `keymap.toml` qui a déjà sa section.

`maxicom --write-config` met les fichiers à jour, puis s'arrête. Avec
`--config <file>`, il part de ce fichier de réglages.

```bash
maxicom --write-config
```

Chaque fichier reçoit les réglages et les commentaires de cette version, et
garde vos valeurs. L'ancien fichier reste à côté sous le nom `config.toml.bak`,
et la commande affiche ce qu'elle a fait à chaque fichier. Un fichier déjà à
jour n'est pas touché.

| Quoi | Devient |
| --- | --- |
| Une valeur que vous avez choisie | Gardée |
| Un réglage que le fichier n'a pas | Ajouté avec sa valeur par défaut, même dans un fichier qui ne contenait que vos changements |
| Une valeur restée à un ancien défaut | Gardée, car on ne peut pas la distinguer d'un choix de votre part. Supprimez la ligne pour avoir le nouveau défaut |
| Une clé que l'application ne connaît pas | Retirée et citée dans la sortie |
| Vos propres commentaires | Retirés, seul le `.bak` les a |
| Une nouvelle touche par défaut dans `keymap.toml` | Ajoutée si sa section n'utilise ni la touche ni son action, et citée dans la sortie. Un défaut que vous aviez retiré exprès peut revenir ainsi |

Un fichier qui ne se charge pas arrête la commande avant toute mise à jour.
`links.toml` n'est pas touché. Un profil fourni avec maxicom et absent du
dossier `profiles` est réécrit ; ceux déjà là restent tels quels.

### Réinitialiser les fichiers {#resetting-the-files}

`maxicom --reset-config` remet les fichiers aux valeurs par défaut de cette
version, sans vos valeurs, puis s'arrête. Il liste les fichiers et demande
d'abord :

```text
Reset these files to the defaults? [y/N]
```

Seuls `y` ou `yes` continuent. Chaque fichier différent des valeurs par défaut
est d'abord gardé à côté en `.bak`, un fichier absent est créé, et la commande
affiche ce qu'elle a fait à chacun.

Elle réinitialise `config.toml` (ou le fichier donné avec `--config`),
`theme.toml`, `keymap.toml`, `highlights.toml`, `triggers.toml` et `plots.toml`,
à leur emplacement par défaut, et les profils fournis avec maxicom, dans le
dossier `profiles` à côté de `config.toml`. `links.toml`, vos liens enregistrés,
et vos propres profils ne sont pas touchés.

Rien n'est chargé avant : la commande marche donc quand un fichier ne se charge
pas et bloque maxicom. Elle apporte aussi les nouveaux défauts que
`--write-config` ne peut pas donner, puisqu'il garde vos valeurs : nouveaux
groupes de surlignages, nouveaux triggers d'exemple.

### Erreurs {#errors}

Un fichier qui ne se charge pas (une erreur TOML, une valeur inconnue, un
mauvais format d'heure) arrête maxicom au démarrage, avec le nom du fichier et
la raison.

Pendant un rechargement, la configuration en cours reste, et un popup dit ce qui
n'a pas marché.

### Clés inconnues {#unknown-keys}

Une clé que `config.toml`, `theme.toml` ou `plots.toml` n'a pas, comme une faute
de frappe, n'arrête pas maxicom : le réglage prend simplement sa valeur par
défaut. Un avertissement la nomme au démarrage et à chaque rechargement.

```text
Unknown keys in config.toml: line_mode.history_sise, mdoe
```

Les champs à l'intérieur d'un style du thème ne sont pas vérifiés ainsi.

## Le popup des réglages {#the-settings-popup}

`Ctrl-a o` ou `Ctrl-a s` (ou `≡` dans la barre d'état) montre les réglages que
vous changez le plus, avec leur valeur et leur touche.

Chaque touche change son réglage tout de suite, pour cette session seulement :
`config.toml` n'est pas écrit. Un clic sur un réglage fait la même chose.

| Touche | Réglage | Touche | Réglage |
| --- | --- | --- | --- |
| `M` | Mode (ligne / terminal) | `E` | Local echo |
| `O` | Encodage du texte | `T` | Timestamps |
| `Z` | Souris | `B` | Vue du panneau des octets bruts |
| `V` | La [courbe](plots.md) suivante | `U` | Add CR |
| `A` | Add LF | `N` | Line Enter (`tx_eol`) |
| `W` | Retour à la ligne | `I` | Début de la suite d'une ligne coupée |
| `P` | Repères des lignes (`prefix_place`) | `D` | Mode d'affichage |
| `S` | Mode de dimension | `R` | Réponses aux requêtes |
| `Y` | Trace des octets | `X` | Backspace (DEL / BS) |
| `F` | [Commentaires](comments.md) affichés | | |

Quand c'est possible, un réglage a la lettre de sa touche après le préfixe :
`M`, `E`, `T`, `B`, `W`, `U` et `A` ici sont `Ctrl-a m`, `e`, `t`, `B`, `w`, `u`
et `a`, et `O` est `Ctrl-a O`. La souris est l'exception : `Ctrl-a M` la change,
mais le popup ne distingue pas `m` de `M`, et `M` est le mode.

### Donner directement une valeur {#setting-a-value-directly}

Une touche inverse son réglage : il faut donc savoir où il en est. La commande
`set` donne directement la valeur voulue, et ne fait rien si le réglage l'a
déjà. C'est idéal pour une [commande nommée](keybindings.md#named-commands) sur
une touche :

```text
set local-echo on
set timestamps off
set size-mode fixed
```

| Réglage | Valeurs |
| --- | --- |
| `local-echo`, `timestamps`, `mouse`, `answer-queries`, `byte-trace`, `add-cr`, `add-lf`, `show-comments` | `on`, `off` |
| `line-wrap` | `word`, `char`, `truncate` |
| `indent-wrap` | `none`, `prefix`, `timestamp` |
| `prefix-place` | `inset`, `border`, `none` |
| `display-mode` | `pretty`, `clean`, `raw`, `hex`, `octal`, `binary` |
| `display-raw` | `off`, `hex`, `octal`, `binary` : ouvre le panneau des octets bruts dans cette base, `off` le ferme |
| `size-mode` | `auto`, `grow_only`, `fixed_cols`, `match_view`, `fixed` |
| `tx-eol` | `crlf`, `cr`, `lf` |
| `backspace` | `del`, `bs` |

Les valeurs sont celles que donne `get`, et se complètent sur la ligne de
commande. Le mode, l'encodage et la courbe ont leurs propres commandes :
`mode line|terminal`, `encoding utf8|ascii|cp437|latin1` et `plot <name>|off`.

### Chemins de la configuration {#config-paths}

Le popup montre aussi le dossier de configuration, et tout fichier mis ailleurs.

- `C`, ou un clic sur le dossier, copie son chemin.
- Le numéro d'un fichier (`1`, `2`...), ou un clic dessus, copie le chemin du
  fichier.

### Disposition {#layout}

Quand l'écran a la place, le popup montre les réglages sur deux colonnes :
General et Newlines, puis Line Mode et Terminal Mode. Sur un écran plus étroit,
il n'a qu'une colonne, et il défile quand l'écran est trop petit.

## Aide {#help}

`Ctrl-a z` (ou `?` dans la barre d'état) liste les touches, par onglets :

| Onglet | Liste |
| --- | --- |
| Prefixed | Les touches après `Ctrl-a` |
| Direct | Les touches sans préfixe |
| Commands | Les commandes de la [ligne de commande](command-line.md), et les touches liées à une ligne de commande |
| Copy | Les touches du mode copie |
| Search | Les touches de la barre de recherche |
| Line | Les touches du mode ligne |
| Term | Les touches du mode terminal |
| Dialog | Les [touches des popups](popups.md) |

Elle montre les touches en cours, avec vos changements. Chaque onglet commence
par dire où ses touches marchent, et quelle touche y mène.

En plus des touches des popups :

| Touche | Effet |
| --- | --- |
| `/` | Filtrer : tapez un mot pour lister les touches et les commandes de tous les onglets qui le contiennent |
| `c` | Copier le chemin du dossier de configuration |

### Filtrer l'aide {#filtering-the-help}

`/` ouvre un champ sous la liste. Pendant que vous tapez, l'aide liste toutes
les touches et commandes dont la touche, le nom ou la description contient le
texte, de tous les onglets, chacune sous le nom de son onglet. La casse n'a pas
d'importance.

Pendant que vous tapez, toutes les touches vont dans le champ. Enter garde le
filtre et rend les touches à la liste, pour parcourir les résultats. Esc efface
le filtre ; un second Esc ferme l'aide. Choisir un autre onglet l'efface aussi.

## Recharger {#reload}

`Ctrl-a r` relit tous les fichiers et les applique. Modifiez un fichier,
rechargez, et voyez le changement sans quitter.

Seul ce que vous avez modifié bouge. Un réglage changé pendant que maxicom
tourne, dans le popup des réglages, avec `set` ou une touche, ou avec une option
au démarrage, garde sa valeur après un rechargement, sauf si vous l'avez aussi
changé dans le fichier : c'est alors la valeur du fichier qui gagne. Une liste,
comme `answer_groups`, compte pour une seule valeur. Les triggers suivent la
même règle, voir [Erreurs et rechargements](triggers.md#errors-and-reloads).

### Réglages qui demandent un redémarrage {#settings-that-need-a-restart}

Quelques réglages ne sont lus qu'au démarrage. Un rechargement vous dit lesquels
ont changé :

- `rx_bytes` ;
- `line_mode.history_size`, `line_mode.send_history_size` ;
- `terminal_mode.history_size`, `terminal_mode.rows`, `terminal_mode.cols` ;
- `sessions.enabled`, `sessions.keep`, `sessions.max_size`.

`plot` est aussi lu au démarrage, mais un rechargement n'en parle pas : il ne
choisit que la courbe de départ, et celle en cours reste.

Une sauvegarde de session en cours garde aussi ses réglages de texte jusqu'à la
session suivante.

## config.toml {#configtoml}

Le fichier par défaut, section par section, avec un lien vers l'explication de
chaque réglage.

Les durées s'écrivent `"500ms"`, `"30s"`, `"4h"` ou `"1d"` (un jour fait 24
heures ; les mois et les années n'ont pas de longueur fixe et sont refusés).

Les heures et les noms de fichiers utilisent des formats strftime : `%Y-%m-%d`
pour la date, `%H:%M:%S` pour l'heure, `%.3f` pour les millisecondes. La liste
complète est celle de
[jiff](https://docs.rs/jiff/latest/jiff/fmt/strtime/index.html#conversion-specifications).

### Premier niveau {#top-level}

| Réglage | Défaut | |
| --- | --- | --- |
| `mode` | `"terminal"` | Le mode au démarrage, `line` ou `terminal` : [Introduction](introduction.md#two-modes) |
| `local_echo` | `false` | Montrer ce que vous envoyez : [Mode ligne](line-mode.md#local-echo), [Mode terminal](terminal-mode.md#local-echo) |
| `add_cr`, `add_lf` | `false` | Lire un LF / CR seul comme CR LF : [Encodage et fins de ligne](encoding-and-newlines.md#received-newlines) |
| `encoding` | `"utf8"` | `utf8`, `ascii`, `cp437`, `latin1` : [Encodage et fins de ligne](encoding-and-newlines.md#text-encoding) |
| `disabled_mode` | `"none"` | `none`, `line` ou `terminal` : le mode où vous ne pouvez pas passer, [Introduction](introduction.md#two-modes) |
| `dual_mode_buffering` | `"always_both"` | `always_both` ou `active_only` : [Introduction](introduction.md#two-modes) |
| `rx_buffer_size` | `4096` | Octets lus d'un coup sur le lien, de 512 à 65536 |
| `rx_bytes` | `"48M"` | Les octets reçus gardés, dans tous les modes, pour le panneau des octets bruts et `raw` : `K`, `M`, `G` ou `T`, au moins 64K. [Panneau des octets bruts](raw-side-panel.md#in-terminal-mode) |
| `show_timestamps` | `false` | L'heure avant les lignes / rangées : [Mode ligne](line-mode.md#timestamps) |
| `timestamp_format` | `"[%H:%M:%S%.3f]"` | Le format strftime de ces heures |
| `inactivity_detach_timeout` | `"4h"` | Détacher un lien inactif depuis ce temps, `"0s"` jamais : [Liens](links.md#idle-links) |
| `plot` | aucune | La courbe affichée au démarrage, par son nom : [Courbes](plots.md#showing-a-plot) |
| `theme_path`, `keybindings_path`, `highlights_path`, `triggers_path`, `links_path`, `plots_path` | aucun | Un autre emplacement pour ce fichier |

### `[line_mode]` {#line_mode}

Voir [Mode ligne](line-mode.md).

| Réglage | Défaut | |
| --- | --- | --- |
| `tx_eol` | `"lf"` | Ce qu'Enter ajoute : `lf`, `cr`, `crlf` |
| `display_mode` | `"pretty"` | `pretty`, `clean`, `raw`, `hex`, `octal`, `binary` |
| `wrap_mode` | `"word"` | `word`, `char`, `truncate` |
| `wrap_indent` | `"timestamp"` | `timestamp`, `prefix`, `none` |
| `history_size` | `250000` | Lignes gardées |
| `send_history_size` | `1000` | Lignes envoyées gardées pour Up / Down |
| `shell_hint` | `true` | Dire une fois que l'appareil ressemble à un shell : [Mode ligne](line-mode.md#the-shell-hint) |
| `show_partial_rx` | `true` | Montrer la ligne encore en train d'arriver |
| `entry_spacing` | `0` | Rangées vides entre les lignes |
| `prefix_place` | `"border"` | Repères des lignes : `border`, `inset`, `none` |
| `inset_prefix` | `{ line = "> ", wrap = "  ", partial = "… " }` | Les repères d'`inset` |
| `unfocused_cursor_glyph` | `"█"` | Le curseur de la saisie quand elle n'a pas le focus |
| `prompt_prefix`, `prompt_vi_prefix` | `"> "`, `"< "` | Le prompt, en écriture / en mode normal vi |
| `prompt_hidden_left`, `prompt_hidden_right` | `"◀"`, `"▶"` | Les repères du texte caché au-delà des bords de la saisie |

### `[terminal_mode]` {#terminal_mode}

Voir [Mode terminal](terminal-mode.md).

| Réglage | Défaut | |
| --- | --- | --- |
| `dimension_mode` | `"auto"` | `auto`, `grow_only`, `match_view`, `fixed_cols`, `fixed` |
| `rows`, `cols` | `24`, `80` | La taille de `fixed` (`cols` pour `fixed_cols`), la plus petite taille d'`auto` |
| `history_size` | `100000` | Lignes de scrollback gardées |
| `empty_fill_char` | `"░"` | Remplit la vue autour de l'écran émulé |
| `unfocused_cursor_glyph` | `"█"` | Le curseur sans le focus |
| `backspace` | `"del"` | Ce qu'envoie la touche Backspace : `del` (`7f`) ou `bs` (`08`), voir [Backspace](terminal-mode.md#backspace) |
| `byte_trace` | `true` | Se souvenir de quels octets reçus ont dessiné quelles cellules, pour relier l'écran et le panneau des octets bruts, voir [La trace des octets](raw-side-panel.md#the-byte-trace). Prend jusqu'à 256 octets par rangée de `history_size` (environ 25 Mo par défaut) et un peu de temps sur un lien rapide (TCP, un replay) ; `false` n'enregistre rien et rend la mémoire |
| `device_clipboard` | `false` | Laisser l'appareil copier dans votre presse-papiers, voir [Copier depuis l'appareil](terminal-mode.md#copying-from-the-device) |
| `enq_answer` | `""` | Renvoyé sur ENQ (l'answerback), rien s'il est vide |
| `answer_groups` | `["status", "identity", "size", "modes", "focus"]` | Les requêtes auxquelles répondre, aucune si la liste est vide, voir [Répondre aux requêtes de l'appareil](terminal-mode.md#answering-the-devices-queries) |
| `notify_unhandled` | `[]` | Une notification qui compte ce que le terminal a reçu sans le traiter, pour ces groupes, voir [Ce que le terminal ne traite pas](terminal-mode.md#what-the-terminal-doesnt-handle) |
| `mark_unhandled` | `[]` | Un marqueur dans la cellule où quelque chose de ces groupes n'a pas été traité, voir [Marqueurs à l'écran](terminal-mode.md#markers-on-the-screen) |

### `[comments]` {#comments}

Comment les [commentaires](comments.md#settings) s'affichent.

| Réglage | Défaut | |
| --- | --- | --- |
| `show` | `true` | Montrer les commentaires |
| `padding` | `true` | Une rangée au-dessus, entre et en dessous des commentaires d'une ligne |
| `bar` | `"inset"` | Où va la barre d'un commentaire : `inset`, `border` |
| `scrollbar` | `true` | Un repère sur la barre de défilement pour chaque commentaire |

### `[link]` {#link}

L'appareil et les réglages de ligne utilisés quand aucun n'est donné. Voir
[Liens](links.md#default-link).

| Réglage | Défaut |
| --- | --- |
| `device` | `""` |
| `baud` | `115200` |
| `bits` | `8` |
| `parity` | `"none"` |
| `stop_bits` | `1` |
| `flow` | `"none"` |
| `dtr`, `rts` | `"keep"`, voir [DTR et RTS à l'ouverture](links.md#dtr-and-rts-on-open) |

### `[capture]`, `[sessions]`, `[screenshot]` {#capture-sessions-screenshot}

Les enregistrements, les sauvegardes de session et leur restauration, et les
captures d'écran. Voir [Capture](capture.md#settings), qui les liste avec leurs
valeurs par défaut.

### `[transfers]` {#transfers}

Où `download` met ce qu'il reçoit. Voir [Recevoir des
fichiers](file-transfers.md#downloading).

| Réglage | Défaut | |
| --- | --- | --- |
| `dir` | `""` | Le dossier, quand la commande n'en nomme pas. Vide : le dossier où maxicom a été lancé. `~` est votre dossier personnel. |
| `xmodem_name` | `"xmodem_%Y%m%d_%H%M%S.bin"` | Le nom d'un fichier XMODEM, qui arrive sans nom, au format strftime |

### `[ui]` {#ui}

| Réglage | Défaut | |
| --- | --- | --- |
| `show_borders` | `false` | Les bordures des cadres, voir [Bordures](#borders) |
| `show_scrollbar` | `true` | La barre de défilement de l'historique |
| `show_status_bar` | `true` | La barre d'état |
| `title_details` | `false` | Plus de détails dans le titre de l'historique, voir plus bas |
| `show_device_title` | `true` | Le titre de fenêtre donné par l'appareil, dans le titre de l'historique, voir [Titre de fenêtre](terminal-mode.md#window-title) |
| `show_device_icon_name` | `false` | Le nom d'icône donné par l'appareil, dans le titre de l'historique, voir [Titre de fenêtre](terminal-mode.md#window-title) |
| `mouse` | `true` | La souris : [Mode copie et souris](copy-mode-and-mouse.md#mouse) |
| `set_window_title` | `true` | Le nom du lien comme titre de la fenêtre de votre terminal, voir [Le titre de la fenêtre](copy-mode-and-mouse.md#the-windows-title) |
| `middle_click_paste` | `true` | Un clic du milieu colle la dernière copie, voir [Coller avec le clic du milieu](copy-mode-and-mouse.md#middle-click-paste) |
| `focus_effects` | `true` | La bordure et le curseur gris quand la fenêtre n'a pas le focus, voir [Curseur](terminal-mode.md#cursor) |
| `transfer_row` | `true` | La ligne de progression pendant l'envoi d'un fichier, voir [La ligne de progression](file-transfers.md#the-progress-row) |
| `notify_copy` | `true` | Une notification après chaque copie, voir [Où va la copie](copy-mode-and-mouse.md#where-the-copy-goes) |
| `animations` | `true` | Les animations qui montrent un client de l'[API](api.md) au travail, toutes ensemble : l'[animation](status-bar.md#sweep) de la barre d'état, et le cadre de l'historique (et celui de la saisie en mode ligne) dans la couleur `api`, qui respire, avec sur chaque côté une comète qui va d'un coin à l'autre au même rythme, par-dessus son titre et sa barre de défilement (bordures activées) ; `false` pour aucune |
| `narration_banner` | `true` | Un popup en haut de la vue avec ce qu'un programme de l'[API](api.md) dit faire (`narrate`), après son nom ; avec `false`, seule la barre d'état le montre au travail |
| `draw_zero_width` | `false` | Envoyer les caractères invisibles (liaisons et sélecteurs d'emoji, tirets conditionnels) à votre terminal, voir [Caractères invisibles](drawn-characters.md#invisible-characters) |
| `draw_unsure_width` | `false` | Envoyer à votre terminal les caractères dont les terminaux n'ont pas tous la même largeur, au lieu d'un `▯`, voir [Caractères de largeur incertaine](drawn-characters.md#characters-of-uncertain-width) |
| `hide_borders_below` | `[60, 16]` | Voir plus bas |
| `hide_scrollbar_below` | `[40, 10]` | Voir plus bas |
| `hide_status_bar_below` | `[35, 6]` | Voir plus bas |

`[ui.status_bar]` (`left`, `center`, `right`, `time_format`, `hover`, `layout`)
a son propre chapitre : [Barre d'état](status-bar.md).

#### Bordures {#borders}

maxicom démarre sans bordures, comme minicom : le texte de l'appareil remplit la
fenêtre, au-dessus d'une barre d'état qui a son propre fond. Avec les bordures,
chaque partie est dans un cadre, ce qui convient bien au mode ligne : la ligne
de saisie se détache du log. Les captures du mode ligne de ce guide et la [vidéo
de l'agent IA](mcp.md#an-agent-at-work) les ont. Pour ce style, changez ces deux
réglages, puis appuyez sur `Ctrl-a r` :

```toml
[ui]
show_borders = true

[ui.status_bar]
layout = "border"   # la barre d'état dans la bordure du bas
```

Les bordures prennent deux colonnes et une rangée de plus : il reste 78x22 pour
le texte dans une fenêtre de 80x24, au lieu de 79x23. Elles ajoutent :

- un titre, et les boutons `[?][≡][×]`, dans la bordure du haut ;
- la bordure grise quand la fenêtre n'a pas le focus ;
- les lumières qui courent le long des bordures quand un client de
  l'[API](api.md) travaille ;
- une place dans la bordure gauche pour les lettres de vos [marques](marks.md),
  les barres des [commentaires](comments.md#in-terminal-mode) et les
  [repères](line-mode.md#row-marks) du mode ligne. Sans bordures, ils vont après
  l'heure ou, en mode ligne, dans une colonne à eux ; en mode terminal sans
  timestamps, c'est le premier caractère de la rangée qui est coloré.

#### Détails du titre {#title-details}

Avec les bordures, le titre de l'historique ne montre que ` maxicom ` par
défaut : la barre d'état dit déjà le mode.

Avec `title_details = true`, il montre aussi les alertes (`!`, `● REC`), le
mode, les tailles de l'émulateur et de la vue, le défilement, le pan et le
préfixe, comme dans ` maxicom [LINE | VIEW 118x19 | LIVE] `. Ce qui ne tient pas
dans la bordure est retiré en entier, jamais coupé.

Le [titre de fenêtre](terminal-mode.md#window-title) de l'appareil vient après
le nom, dans la place laissée par le reste, coupé pour tenir.

Un clic sur `SCROLL +n` revient à la sortie en direct, et un clic sur `PAN +n`
au bord gauche.

#### Petites fenêtres {#small-windows}

`hide_borders_below`, `hide_scrollbar_below` et `hide_status_bar_below` prennent
chacun une taille `[cols, rows]`. Tant que la fenêtre est plus étroite ou plus
basse que cela, la partie n'est pas dessinée, pour laisser la place au contenu.

```toml
hide_borders_below = [60, 16]     # avec show_borders = true ; 80x24 les garde
hide_scrollbar_below = [40, 10]
hide_status_bar_below = [35, 6]   # une rangée à elle une fois les bordures parties
```

Les valeurs par défaut cachent d'abord les bordures et la barre d'état en
dernier. `0` désactive un côté.

Les réglages eux-mêmes ne changent pas : une fenêtre plus grande ramène les
parties.

Quand le préfixe est actif, une barre d'état cachée ainsi s'affiche par-dessus
la dernière rangée de la vue, pour que vous voyiez le préfixe et le lien. La vue
garde sa taille. `show_status_bar = false` la cache pour de bon.

### `[ui.marks]` {#uimarks}

Comment les [marques](marks.md#how-marks-show) de l'historique s'affichent.

| Réglage | Défaut | |
| --- | --- | --- |
| `letters` | `true` | La lettre d'une marque dans la colonne gauche de l'historique |
| `scrollbar` | `true` | Les lettres des marques sur la barre de défilement |
| `flash` | `true` | La ligne où un saut arrive clignote, tout comme la ligne d'un résultat de recherche après un [replay jusqu'à lui](capture.md#replaying-up-to-a-search-hit) |

### `[raw_side]` {#raw_side}

Voir [Panneau des octets bruts](raw-side-panel.md#size-and-position).

| Réglage | Défaut | |
| --- | --- | --- |
| `view` | `"off"` | `off`, `hex`, `octal`, `binary` |
| `orientation` | `"right"` | `right` ou `bottom` |
| `split_percent` | `40` | de 10 à 85 |

### `[plot_side]` {#plot_side}

Où s'affiche une courbe. Voir [Courbes](plots.md#size-and-position).

| Réglage | Défaut | |
| --- | --- | --- |
| `orientation` | `"bottom"` | `bottom` ou `right` |
| `split_percent` | `35` | de 10 à 85 |

### `[command_line]` {#command_line}

Voir [Ligne de commande](command-line.md#look).

| Réglage | Défaut | |
| --- | --- | --- |
| `layout` | `"popup"` | `popup` ou `status_bar` |
| `history_size` | `100` | Lignes gardées |

### `[api]` {#api}

Un socket local que des scripts et d'autres programmes utilisent pour parler à
ce maxicom, décrit dans [API](api.md). Seul votre utilisateur peut s'y
connecter. Un rechargement le démarre ou l'arrête, et applique les niveaux
ci-dessous aux programmes déjà connectés.

| Réglage | Défaut | |
| --- | --- | --- |
| `enabled` | `false` | Écoute sur `maxicom-<pid>.sock` dans le dossier d'exécution (`$XDG_RUNTIME_DIR/maxicom`), sinon dans `maxicom-<uid>` du dossier temporaire (`/tmp`, `$TMPDIR` sous macOS) ; sous Windows, le pipe `\\.\pipe\maxicom-<pid>` |
| `read` | `"on"` | Lire l'état : requêtes, événements. `off` ou `on` |
| `control` | `"on"` | Changer maxicom lui-même : la vue, les marques, les réglages. `off`, `ask` ou `on` |
| `device` | `"off"` | Toucher l'appareil : envois, DTR et RTS, réglages de ligne, ouverture d'un lien, triggers et profils. `off`, `ask` ou `on` |
| `ask_timeout` | `"30s"` | Combien de temps un `ask` attend votre réponse avant de refuser |
| `client_idle` | `"10m"` | Combien de temps un programme occupé (`busy on`) ou qui raconte (`narrate`) peut rester sans appel avant que maxicom y mette fin, pour qu'un agent planté ne reste pas affiché comme occupé. Un [appelant](api.md#who-calls) est annoncé de nouveau ensuite |

`off` refuse, `on` autorise, et `ask` vous montre ce que le programme veut
lancer, pour l'autoriser ou le refuser ([Popups](popups.md#questions)). Un
programme ne peut pas changer ces niveaux : vous seul le faites, dans ce
fichier. La requête `commands` montre le niveau que demande chaque commande, et
`disconnect-clients` déconnecte tous les programmes ([Ligne de
commande](command-line.md#waiting-and-stopping)).
