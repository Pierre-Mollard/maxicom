# Barre d'état {#status-bar}

La barre d'état est construite avec trois modèles, `left`, `center` et `right`,
dans la section `[ui.status_bar]` de `config.toml`. Ils sont écrits dans un
petit langage fait de texte, de variables et de blocs avec un style : vous
pouvez donc changer ce que montre la barre, ses couleurs, et ce que fait un
clic. `Ctrl-a r` applique un changement.

![La barre d'état par défaut avec un trigger armé et un enregistrement en cours](../images/status-bar.png)

## Un premier exemple {#a-first-example}

```toml
[ui.status_bar]
left = "[ {mode} ](bg=main fg=black bold) {port} [{baud}](primary)"
```

Cela montre le mode dans un badge coloré, le port en texte simple, puis le baud
rate dans la couleur principale. Toutes les parties de la barre sont faites
ainsi.

## Syntaxe {#syntax}

| Écrivez | Pour | Exemple |
| --- | --- | --- |
| `plain text` | Du texte dans le style de base de la barre (`status_bar` dans le thème) | `RX:` |
| `{variable}` | Une valeur remplie par maxicom, voir [Variables](#variables) | `{baud}` |
| `[content](style)` | Du texte et des variables dans un [style](#styles) | `[{baud}](primary)` |
| `[content](cond?yes:no)` | Un style choisi par une [condition](#conditions) | `[REC](rec?warn:hide)` |
| `(style1 style2)` | Plusieurs éléments de style groupés, dans la branche d'une condition | `rec?(fg=warn bold):hide` |
| `\` à la fin d'une ligne | Joint la ligne suivante, sans son indentation | voir plus bas |

Le texte simple est sur le fond de l'interface, sauf si la disposition est
`band`.

## Plusieurs lignes {#several-lines}

Un long modèle se lit mieux avec un bloc par ligne, chaque ligne sauf la
dernière finissant par `\`.

Utilisez une chaîne `'''` : TOML garde le `\` et la barre d'état joint les
lignes. (Dans une chaîne `"""`, c'est TOML qui joint les lignes.) Le fichier de
configuration par défaut est écrit ainsi :

```toml
right = '''
[RX: {rx_bytes:4h}](muted prio=3)\
    [ | ](muted prio=3)\
    [TX: {tx_bytes:4h}](muted prio=3)\
    ...'''
```

L'indentation de la ligne suivante est retirée, mais un espace avant le `\`
reste, comme entre `[{time}](...)` et `[| ](...)` plus bas.

## La barre par défaut {#the-default}

```toml
[ui.status_bar]
left = '''
[ {mode} ](client_active?(bold sweep=api):prefix?(bg=secondary fg=black bold):mark?(bg=good fg=black bold):search?(bg=search fg=black bold):copy_raw?(bg=selection_raw fg=black bold):copy?(bg=selection fg=black bold):(fg=primary bold))\
    [|](muted prio=3)\
    [ {port}](link prio=3)\
    [ |](device?muted:hide prio=3)\
    [ ](device?:hide prio=2)\
    [{baud}](text prio=2)\
    [ ](device?:hide prio=4)\
    [{framing}](text prio=4)\
    [ |](term?muted:hide prio=4)\
    [ {cursor_keys}](term?muted:hide prio=4)'''
center = '''
[◎ {trigger_count}](armed?muted:hide)\
    [ ](armed?muted:hide)\
    [∿ {plot}](plot?(frozen?(fg=warn bold):(fg=secondary)):hide prio=5)\
    [ ](plot?muted:hide prio=5)\
    [+CR](add_cr?(fg=secondary bold):hide click=toggle-add-cr)\
    [ ](add_cr?muted:hide)\
    [+LF](add_lf?(fg=secondary bold):hide click=toggle-add-lf)\
    [ ](add_lf?muted:hide)\
    [◀](wide?(pan_left?secondary:muted):hide click=pan-left)\
    [ ](wide?muted:hide)\
    [{pan_offset:>3}/{pan_max:<3}](wide?muted:hide)\
    [ ](wide?muted:hide)\
    [▶](wide?(pan_alert?(fg=warn bold):(pan_right?secondary:muted)):hide click=pan-right)'''
right = '''
[RX: {rx_bytes:4h}](muted prio=3)\
    [ | ](muted prio=3)\
    [TX: {tx_bytes:4h}](muted prio=3)\
    [ | ](muted prio=4)\
    [{time}](muted prio=4) \
    [| ](clients?muted:rec?muted:mashing?muted:replaying?muted:has_scroll?muted:hide prio=3)\
    [API {clients}](clients?(client_active?(fg=api bold):api):hide prio=1)\
    [ ](clients?muted:hide prio=1)\
    [● REC](rec?(fg=warn bold):hide click=record prio=1)\
    [ ](rec?muted:hide prio=1)\
    [⟳ mash](mashing?(fg=secondary bold):hide click=cancel prio=1)\
    [ ](mashing?muted:hide prio=1)\
    [▷ {replay_state} {replay_percent:>3}%](replaying?(fg=secondary bold):hide prio=2)\
    [ ](replaying?muted:hide prio=2)\
    [« live](replaced?(fg=main bold):hide click=toggle-attach prio=1)\
    [ ](replaced?muted:hide prio=1)\
    [{scroll_pos_up}](has_scroll?muted:hide prio=2)\
    [ ](has_scroll?muted:hide prio=2)\
    [?](borders?hide:secondary click=help hover=(bg=primary fg=black))\
    [ ](borders?hide:muted)\
    [≡](borders?hide:secondary click=settings hover=(bg=secondary fg=black))\
    [ ](borders?hide:muted)'''
time_format = "%H:%M:%S"
hover = "reversed"
layout = "band"
```

Ce qui a besoin de vous est au bout à droite : les clients de l'[API](api.md)
connectés (`API 2` dans la couleur `api` de la palette, en gras quand l'un agit
ou lit), un enregistrement (`● REC`), un `mash` que vous pouvez annuler, un
replay et son bouton `« live`, après un `|` quand l'un d'eux ou la position du
défilement s'affiche. Quand la barre est trop étroite, ils restent après la
disparition de RX / TX (voir [Quand ça ne tient pas](#when-it-doesnt-fit)). Le
centre garde les états que vous réglez : triggers armés, courbe, `+CR`, `+LF` et
pan.

`?` et `≡` ne s'affichent que sans bordures : avec elles, la bordure du haut a
`[?][≡][×]`.

## Variables {#variables}

| Variable | Valeur | Exemple |
| --- | --- | --- |
| `{mode}` | `TERM` ou `LINE`, `COPY` en mode copie, `SRCH` pendant que vous tapez une recherche, `MARK` pendant qu'une marque attend sa lettre | `TERM` |
| `{port}` | L'adresse de l'appareil, le nom d'un lien enregistré, ou l'appareil et le nombre d'un [replay de groupe](capture.md#replaying-a-group) ; `no device` avant le choix d'un lien | `/dev/ttyUSB0`, `tcp://192.168.1.50:4000`, `board`, `ttyUSB0 · 12 sessions` |
| `{baud}` | Le baud rate ; `raw` ou `telnet` pour un lien TCP raw ou telnet | `115200` |
| `{framing}` | Le framing série ; `TCP` pour un lien TCP raw ou telnet | `8N1` |
| `{rx_bytes}` / `{tx_bytes}` | Le nombre d'octets reçus / envoyés | `1024` |
| `{time}` | L'heure locale, au format `time_format` | `21:45:00` |
| `{pan_left}` / `{pan_right}` | Le pan possible à gauche / à droite | `◀ (3)`, `!(2) ▶` |
| `{pan_offset}` | Les colonnes passées depuis le bord gauche | `3` |
| `{pan_max}` | Les colonnes que la vue peut parcourir en tout | `117` |
| `{scroll_pos}` / `{scroll_pos_up}` | La position : `All`, `Bot`, `Top`, `42%` / en majuscules, toujours sur 3 colonnes (` 5%`, de 1 à 99 entre les deux bouts) | `BOT` |
| `{scroll_percent}` | Le pourcentage en nombre : 0..100 | `42` |
| `{scroll_offset}` | Les lignes remontées depuis la fin | `15` |
| `{scroll_max}` | La profondeur totale du scrollback | `500` |
| `{copy_side}` | Le panneau du curseur de copie, `TXT` ou `RAW`, vide hors du mode copie | `RAW` |
| `{cursor_keys}` | Le mode des touches curseur choisi par l'appareil, `NOR` ou `APP` (application : les flèches envoient `ESC O A`), vide en mode ligne | `APP` |
| `{send_file}` / `{send_percent}` | Le fichier envoyé par `send-file` ou `upload` (vide s'il n'y en a pas) / la part envoyée, 0..100 | `fw.hex` |
| `{send_rate}` | Ses octets par seconde jusqu'ici, un nombre : `{send_rate:4h}` écrit `11K` | `11520` |
| `{send_eta}` | Le temps restant à ce débit, vide tant qu'il n'est pas connu | `0:05` |
| `{trigger_count}` | Le nombre de triggers armés | `2` |
| `{trigger_names}` | Les noms des triggers armés | `login, u-boot` |
| `{replay_file}` | Le fichier lu par un replay, le nombre d'un replay de groupe, vide s'il n'y en a pas | `boot.raw`, `12 sessions` |
| `{replay_state}` | `RUN`, `PAUSE`, `END`, vide sans replay | `PAUSE` |
| `{replay_percent}` | La part du fichier déjà lue, 0..100 | `42` |
| `{replay_read}` / `{replay_size}` | Les octets lus / la taille du fichier | `4096` |
| `{plot}` | La [courbe](plots.md) affichée, vide s'il n'y en a pas | `pid` |
| `{profiles}` | Les profils du lien, dans l'ordre où ils sont posés, vide s'il n'y en a pas | `board, proj` |
| `{device_title}` | Le titre de fenêtre donné par l'appareil, vide s'il n'y en a pas, voir [Titre de fenêtre](terminal-mode.md#window-title) | `root@board: ~` |
| `{device_icon_name}` | Le nom d'icône donné par l'appareil, vide s'il n'y en a pas | `board` |
| `{clients}` | Le nombre de clients de l'[API](api.md) connectés, vide s'il n'y en a pas | `2` |

La barre par défaut ne montre pas `{copy_side}` : en mode copie, le badge du
mode affiche `COPY`, et c'est sa couleur qui dit dans quel panneau. Pour le
montrer, ajoutez ce bloc après celui de `{mode}` :

```text
[ {copy_side} ](copy_raw?(fg=selection_raw bold):copy?(fg=selection bold):hide)
```

## Formats {#formats}

`{name:spec}`, avec spec `[<>^][0][width][h]` :

| Écrivez | Pour |
| --- | --- |
| `{rx_bytes:8}` | Compléter à 8 colonnes (les nombres à droite, le texte à gauche) |
| `{port:<12}` | Aligner avec `<`, `>` ou `^` (au centre) |
| `{rx_bytes:08}` | Compléter un nombre avec des zéros |
| `{rx_bytes:4h}` | Une taille courte avec une lettre d'unité (`1.0K`, `12K`, `1.2M`), sur 4 colonnes |

Une valeur plus longue n'est jamais coupée ; un format mal écrit reste tel quel.

## Le pan {#the-pan}

La position du pan ne s'affiche qu'à un endroit : dans la barre quand un modèle
utilise une variable de pan, sinon par des flèches dans la bordure du bas de
l'historique.

La partie centrale par défaut la montre comme `◀ offset/max ▶`, complétée pour
ne pas bouger pendant le pan.

## Conditions {#conditions}

Une condition choisit le style d'un bloc : `[REC](rec?(fg=warn bold):hide)`
montre `REC` dans la couleur d'avertissement pendant un enregistrement, et le
cache sinon. Les conditions s'enchaînent : `prefix?(...):copy?(...):(...)`.

| Condition | Alias | Vraie quand |
| --- | --- | --- |
| `prefix` | | Le préfixe (`Ctrl-a`) est actif |
| `mark` | `mark_pending` | Une [marque](marks.md) attend sa lettre |
| `line` / `term` | `linemode` / `terminal` | Mode ligne / terminal |
| `copy` | `copymode` | Mode copie |
| `copy_raw` | `raw_cursor` | Le curseur de copie est dans le panneau des octets bruts |
| `search` | | La barre de recherche est ouverte |
| `overlay` | `popup` | Un popup est ouvert |
| `focused` | | La fenêtre a le focus du bureau |
| `borders` | `border` | Les bordures sont dessinées : activées, et la fenêtre pas sous `hide_borders_below` |
| `mouse` | | La souris est activée |
| `rec` | `logging` | Un enregistrement tourne |
| `session` | `backup` | La sauvegarde de session tourne |
| `line_settings` | `serial` | Le lien a des réglages de ligne : un port série ou un lien RFC 2217, pas un lien TCP raw ou telnet dont le pont les fixe |
| `device` | `picked` | Un appareil est choisi, ou un replay joue : pas l'attente `no device` d'un démarrage sans appareil |
| `add_cr` / `add_lf` | | Add CR / add LF est activé |
| `app_cursor` | `decckm` | Mode terminal, et l'appareil a activé les touches curseur application (`APP`) |
| `sending` | `send_file` | Un fichier est en cours d'envoi (`send-file`, `upload`) |
| `armed` | `trigger` | Un trigger est armé |
| `mashing` | `mash` | `mash` tourne |
| `replaying` | `replay` | Un replay a pris la place du lien, terminé ou non |
| `replaced` | `live_behind` | Ce replay occupe la place d'un lien en direct, où `toggle-attach` (le `« live` de la barre par défaut) revient |
| `plot` | `plotting` | Une [courbe](plots.md) est affichée |
| `frozen` | `plot_frozen` | Le graphique de la courbe est figé |
| `profiles` | `profile` | Le lien a des profils |
| `device_title` | `title` | L'appareil a donné un titre de fenêtre |
| `device_icon_name` | `icon_name` | L'appareil a donné un nom d'icône |
| `clients` | `client` | Un client de l'[API](api.md) est connecté : un script, `maxicom cli`, un agent avec `maxicom mcp` |
| `client_active` | | Un client est au travail : une de ses commandes tourne (un `sleep`, un `send`, un `wait-for`, une commande pour laquelle on vous demande), ou il en a lancé une, demandé une valeur ou s'est abonné dans la dernière seconde |
| `is_live` | `live`, `is_bottom`, `bottom`, `bot` | La vue suit la sortie en direct |
| `is_top` | `top` | La vue est tout en haut |
| `is_scrolled` | `scrolled`, `paused` | La vue est remontée dans l'historique |
| `scroll_up` / `scroll_down` | `can_scroll_up` / `can_scroll_down` | Il y a de l'historique au-dessus / en dessous de la vue |
| `has_scroll` | | L'historique est plus haut que la vue |
| `panned` | `pan`, `panning` | La vue est déplacée sur le côté |
| `pan_left` / `pan_right` | `can_pan_left` / `can_pan_right` | Elle peut aller à gauche / à droite |
| `pan_alert` | `pan_right_alert` | Il y a du contenu non lu à droite |
| `wide` | `pannable` | Le contenu est plus large que la vue |
| `new_data` | `unread`, `missed` | Des données sont arrivées pendant que la vue était remontée |

## Styles {#styles}

Le style d'un bloc est un ou plusieurs des éléments ci-dessous, séparés par des
espaces : `[{baud}](primary bold prio=2)`. Dans une condition, une branche avec
plusieurs éléments est groupée entre parenthèses :
`[REC](rec?(fg=warn bold):hide)`.

### Couleurs {#colors}

Une couleur seule donne la couleur du texte : `[{baud}](primary)`. Avec
`fg=<color>` et `bg=<color>`, vous réglez l'une ou l'autre ; `fg=none` et
`bg=none` les effacent.

| Couleurs | Viennent de |
| --- | --- |
| `main` (ou `primary`), `secondary`, `ternary`, `text`, `muted`, `warn` (`warning`), `good` (`ok`, `success`), `unselected`, `api` | La [palette](theme.md#palette) du thème |
| `selection`, `selection_raw` | Le fond de `[ui.selection]` / `[ui.selection_raw]`, que prend le badge du mode par défaut en mode copie |
| `search` | Le fond de `[search.search_indicator]`, que prend le badge du mode par défaut pendant que vous tapez une recherche |
| `match`, `match_active` | Les surbrillances de la recherche |
| `border` | La couleur du cadre, pour des séparateurs qui s'y fondent |
| `bar` | Le fond de la barre |
| `link` | La couleur du lien en cours, comme dans la liste des sessions : sa [couleur enregistrée](saved-links.md#its-color), ou une de celles de `[palette] links` : `[{port}](link)` |
| `black`, `red`, `green`, `yellow`, `blue`, `magenta`, `cyan`, `gray`, `darkgray`, `white` | Des couleurs par leur nom |
| `#RRGGBB` | Une couleur exacte |

### Modificateurs {#modifiers}

`bold`, `dim`, `italic`, `underlined` (`underline`), `reversed` (`reverse`),
`crossed`, `slow_blink` (`sblink`), `rapid_blink` (`rblink`), et `reset`
(`default`).

`hide` (`hidden`, `none`) retire le bloc.

### Animation {#sweep}

`sweep=<color>` dessine le bloc sur le fond de la barre et déplace une lumière
douce de cette couleur d'un bout à l'autre du bloc, aller et retour, en
ralentissant à chaque bout ; chaque cellule garde au moins 4 % de la couleur. Le
texte est dans la couleur de l'animation, plus clair sous la lumière (plus foncé
sur une barre claire). L'animation remplace les autres couleurs du bloc : le
badge du mode par défaut s'anime dans la couleur `api` de la palette tant qu'un
client de l'[API](api.md) est au travail (`client_active`), même par-dessus les
couleurs du préfixe et du mode copie. Vous voyez ainsi d'un coup d'œil qu'un
script ou un agent travaille ; le texte du badge dit toujours `COPY`, `SRCH` ou
`MARK`.

Elle accepte toutes les couleurs ci-dessus ; la lumière n'est douce que si la
couleur et le fond de la barre sont tous deux `#RRGGBB`, sinon ses cellules les
plus claires prennent la couleur et le reste ne change pas.

La barre est redessinée 25 fois par seconde seulement pendant qu'un bloc
s'anime. `animations = false` dans [`[ui]`](settings.md#ui) arrête toutes ces
animations.

### Souris {#mouse}

- `click=<action>` lance une action des touches quand on clique sur le bloc, par
  exemple `help`, `settings`, `quit` ou `record`.
- `hover=<style>` donne un style au bloc quand la souris est dessus, par exemple
  `hover=(bg=main fg=black)`. `hover=none` le désactive.

Les blocs sans `hover=` prennent le `hover` de `[ui.status_bar]` (`"reversed"`
par défaut, `"none"` pour rien).

`click=` et `hover=` ne font pas partie du style : ils restent les mêmes dans
les deux branches d'une condition.

Le survol couvre tout le bloc, espaces compris. Mettez l'espacement d'un bloc
dans un bloc à part avec la même condition, comme le fait la barre par défaut,
pour que le survol ne prenne que le texte :

```text
[● REC](rec?(fg=warn bold):hide click=record)[ ](rec?muted:hide)
```

## Quand ça ne tient pas {#when-it-doesnt-fit}

Donnez `prio=N` à un bloc pour dire son importance, `1` étant le plus important.
Quand la barre est trop étroite, elle essaie, dans l'ordre :

1. les formes courtes : `{port}` en `ttyUSB0` (un lien enregistré garde son
   nom), les nombres d'octets en `1.2K`, le pan en `◀3`, `{trigger_names}` et
   `{profiles}` réduits au premier nom et au nombre des autres ;
2. retirer les blocs au `prio` le plus élevé, puis le suivant, et ainsi de
   suite ;
3. retirer la partie centrale ;
4. couper la partie droite par sa gauche.

Les blocs sans `prio=`, et le texte simple, restent toujours.

Les blocs au même `prio` partent ensemble : donnez donc à un séparateur le même
`prio` qu'au bloc qu'il accompagne.

## Clics {#clicks}

### Clics par défaut {#default-clicks}

Un bloc sans `click=` fait ce que suggère sa première variable :

| Variable | Un clic |
| --- | --- |
| `{mode}` | Passe de LINE à TERM |
| `{baud}`, `{framing}` | Ouvre les réglages du lien (`{port}` ne fait rien) |
| `{copy_side}` | Change le panneau du curseur de copie |
| `{pan_left}`, `{pan_right}` | Pan vers la gauche / la droite |
| `{pan_offset}`, `{pan_max}` | Retour au bord gauche |
| `{send_file}`, `{send_percent}`, `{send_rate}`, `{send_eta}` | Arrête l'envoi du fichier |
| `{plot}` | Fige / libère la courbe |
| `{clients}` | Ouvre les [clients de l'API](api.md#the-clients-popup) |
| `{scroll_pos}`, `{scroll_pos_up}`, `{scroll_percent}`, `{scroll_offset}` | Retour à la sortie en direct |

Une variable dans du texte simple, hors de `[...]`, est cliquable à elle seule.

### Blocs de défilement et de pan {#scroll-and-pan-blocks}

`click=` peut lancer ces actions de défilement et de pan : `scroll-up`,
`scroll-down`, `page-up`, `page-down`, `scroll-to-top`, `scroll-to-bottom`,
`pan-left`, `pan-right`, `pan-home` (retour au bord gauche) et `pan-end` (à la
fin de la ligne).

- Elles ne déplacent que la vue. En mode copie, le curseur de copie reste où il
  est.
- Les actions d'un pas (`scroll-up`, `scroll-down`, `page-up`, `page-down`,
  `pan-left`, `pan-right`) se répètent tant que vous tenez le bouton sur leur
  bloc, jusqu'à ce que le pointeur en sorte.
- La molette sur un bloc de pan déplace l'historique sur le côté.

Un bloc de défilement à vous :

```text
[▲](click=page-up)[{scroll_percent:>3}%](muted)[▼](click=page-down)
```

### Les indicateurs du cadre de l'historique {#the-history-boxs-indicators}

Ils réagissent aussi aux clics :

- `◀ (n)` et `(n) ▶`, dans la bordure du bas, font un pan ;
- `SCROLL +n`, dans le titre, revient à la sortie en direct ;
- `PAN +n`, dans le titre, revient au bord gauche.

## Disposition {#layout}

`layout`, dans `[ui.status_bar]`, dit où la barre est dessinée :

| Disposition | Où |
| --- | --- |
| `line` | Sur une rangée à elle, en texte simple sur le fond de l'interface |
| `band` (par défaut) | Sur une rangée remplie avec le fond de `status_bar` |
| `border` | Dans la bordure du bas du dernier cadre : la saisie en mode ligne, l'historique en mode terminal (une barre de recherche prend alors une rangée au-dessus) |
| `box` | Dans un cadre à elle, haut de 3 rangées |

`border` et `box` demandent les [bordures](settings.md#borders) ; sans elles,
ils deviennent `line`. Avec les bordures, `line` et `band` sont en retrait d'une
colonne de chaque côté.

## Format de l'heure {#time-format}

`time_format` (`"%H:%M:%S"` par défaut) est le format strftime de `{time}`.
