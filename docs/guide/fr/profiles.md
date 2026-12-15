# Profils {#profiles}

Un profil est un fichier de touches, de commandes nommées, de surlignages, de
triggers et de courbes que maxicom ajoute à sa configuration tant qu'un lien
l'utilise. Servez-vous-en pour donner à une carte ses touches de reset et ses
couleurs de log, ou à un projet ses courbes, sans rien changer pour vos autres
appareils.

Un lien sans profil marche exactement comme avant. Les profils ne font
qu'ajouter à la configuration, et seulement tant qu'un lien qui les nomme est
ouvert.

## Le dossier des profils {#the-profiles-folder}

Les profils sont dans le dossier `profiles`, à côté de `config.toml`, un fichier
par profil : le profil `board` est `profiles/board.toml`. Avec
`--config <file>`, c'est le dossier à côté de ce fichier qui est utilisé.

Le popup des profils (voir [plus bas](#the-profiles-popup)) montre le chemin du
dossier, et `c` le copie.

## Ce que contient un profil {#what-a-profile-holds}

Chaque partie est facultative. Un profil ne contient que ce qu'il écrit, et
chaque partie a le format de son fichier de configuration :

```toml
description = "My board: reset keys, log colors, a crash notice"
enabled = true
on_load = "mode line"
on_open = "board-reset"

[prefixed]
h = "board-reset"
H = "bootloader"

[commands]
board-reset = { run = "dtr off; rts on; sleep 100; rts off", help = "Reset through RTS" }
bootloader = { run = "dtr off; rts on; sleep 100; dtr on; rts off", help = "Start the bootloader" }

[highlights.error-lines]
line_start = ["ERROR:"]
fg = "Red"

[triggers.crash]
match = "Fatal exception"
run = 'notify error "the board crashed"'
rearm = true
armed = true

[plots.heap]
separator = "="
keys = ["heap"]
```

| Partie | Format | Chapitre |
| --- | --- | --- |
| `description` | Une ligne, affichée dans le popup des profils | |
| `enabled` | `false` désactive le profil, voir [En désactiver un](#turning-one-off) | |
| `on_load` | Une ligne de commande lancée quand le profil est posé, voir [Lancer des commandes](#running-commands) | [Ligne de commande](command-line.md) |
| `on_open` | Une ligne de commande lancée quand le lien s'ouvre, voir [Lancer des commandes](#running-commands) | [Ligne de commande](command-line.md) |
| `[prefixed]`, `[direct]`, `[line_mode]`, `[terminal_mode]`, `[search_mode]`, `[copy_mode]`, `[dialog]` | Les sections de `keymap.toml` | [Raccourcis clavier](keybindings.md) |
| `[commands]` | Des commandes nommées, comme dans `keymap.toml` | [Commandes nommées](keybindings.md#named-commands) |
| `[highlights.<name>]`, ou des mots sous `[highlights]` | Les entrées de `highlights.toml` | [Surlignages](highlights.md) |
| `[triggers.<name>]` | Les règles de `triggers.toml` | [Triggers](triggers.md) |
| `[plots.<name>]` | Les courbes de `plots.toml` | [Courbes](plots.md) |

Un profil n'a pas de réglages de ligne : le baud rate et le framing
appartiennent au lien, dans [`links.toml`](saved-links.md) ou sur la ligne de
commande. Une table `[link]` dans un profil est ignorée, avec un avertissement.

## Lancer des commandes {#running-commands}

Un profil peut lancer deux [lignes de commande](command-line.md) à lui, à deux
moments différents.

`on_load` est lancée quand le profil est posé : au démarrage, quand un lien qui
le nomme s'ouvre, et avec `profile load`. C'est l'endroit pour des réglages,
comme le mode où la sortie de la carte se lit le mieux :

```toml
on_load = "mode line; set timestamps on"
```

Un profil ne contient pas lui-même de réglages : `on_load` les change comme si
vous aviez tapé la ligne, et ils restent tels quels quand le profil est retiré.
Comme celle d'un trigger, cette ligne ne peut ni ouvrir un popup ni attendre une
touche, voir [Triggers](triggers.md#the-file). Elle n'est lancée que pour un
profil nouveau dans la pile : poser un autre profil par-dessus n'annule donc pas
ce que vous avez changé depuis.

`on_open` est lancée une fois le lien ouvert : au démarrage, quand vous
rattachez et avec `open`. Elle n'est pas lancée quand maxicom rouvre tout seul
un port perdu, car une carte qui redémarre sur `on_open` et perd son port USB
tournerait en boucle. Servez-vous-en pour redémarrer la carte, et recevoir ainsi
tout son log de boot :

```toml
on_open = "board-reset"
```

Quand les deux sont à lancer, `on_load` passe en premier, puis `on_open`, avant
toute commande encore en attente. Avec plusieurs profils, chaque nouveau lance
son `on_load` dans l'ordre de la pile, et seul le dernier `on_open` de la pile
est lancé. Une ligne illisible est signalée par un avertissement, `on_load: ...`
ou `on_open: ...`.

## Comment un profil s'ajoute {#how-a-profile-is-added}

Un profil s'ajoute aux fichiers de configuration et passe avant eux quand ils se
rencontrent :

| Partie | Ce qui se passe |
| --- | --- |
| Touches | Une touche remplace la même touche de sa section, quelle que soit son écriture (`F6` et `f6` sont la même) |
| Commandes nommées | Une commande du même nom remplace celle de la configuration, les autres sont ajoutées |
| Surlignages | Ajoutés après ceux de la configuration, donc dessinés par-dessus. Un surlignage du même nom le remplace |
| Triggers | Un trigger du même nom remplace celui de la configuration, les autres sont ajoutés |
| Courbes | Une courbe du même nom remplace celle de la configuration à sa place, les autres sont ajoutées à la fin |

Les fichiers de configuration eux-mêmes ne changent jamais : maxicom reconstruit
sa configuration à partir d'eux et des profils à chaque changement de profil.

Un profil est vérifié comme les fichiers de configuration : ses triggers doivent
être valides, ses courbes lisibles, et ses touches doivent nommer des actions ou
des commandes. Une erreur nomme le profil et son fichier.

## Donner ses profils à un lien {#giving-a-link-its-profiles}

Un lien enregistré nomme ses profils dans `links.toml` :

```toml
[[link]]
name = "board"
address = "/dev/ttyUSB0"
profiles = ["board", "weather"]
```

Le formulaire du lien a un champ Profiles pour eux, séparés par des virgules
(voir [Liens enregistrés](saved-links.md#editing-in-the-app)). Enregistrer un
lien avec un profil qui n'a pas de fichier vous avertit, et l'enregistre quand
même.

`--profile <name>` donne des profils à n'importe quel lien, enregistré ou non,
après ceux du lien enregistré. Répétez-le pour plusieurs profils :

```bash
maxicom /dev/ttyUSB0 --profile board --profile weather
```

Au démarrage, un profil qui ne se charge pas arrête maxicom avec son erreur.

## Plusieurs profils {#several-profiles}

Un lien peut avoir plusieurs profils, par exemple celui d'une carte et celui
d'un projet. Ils sont ajoutés dans l'ordre : en cas de conflit, le dernier
gagne. Avec `profiles = ["board", "weather"]`, une touche définie par les deux
fait ce que dit `weather`.

## Quand le lien change {#when-the-link-changes}

Les profils suivent le lien. Quand vous ouvrez un autre lien, depuis le
répertoire ou avec `open`, le nouveau apporte ses profils et les anciens sont
retirés. Un lien qui n'est pas enregistré n'en a pas.

Le changement se fait une fois le nouveau lien ouvert : s'il ne s'ouvre pas,
maxicom revient à l'ancien lien avec ses profils. Un profil qui ne se charge pas
ouvre alors un popup d'erreur, et les profils en cours restent.

Un rechargement (`Ctrl-a r`) relit les fichiers de configuration et y ajoute à
nouveau les mêmes profils.

## Les changer pendant l'exécution {#changing-them-while-running}

| Commande | Effet |
| --- | --- |
| `profile load <name>` | Ajoute le profil par-dessus ceux du lien. Les noms se complètent. |
| `profile unload <name>` | Le retire |
| `profile` | Dit quels profils sont en cours |
| `profiles` | Ouvre le popup des profils |

Un changement dure jusqu'au prochain changement de lien. Il n'est pas écrit dans
`links.toml` : modifiez le lien pour le garder.

## Le popup des profils {#the-profiles-popup}

`Ctrl-a P` (ou Profiles dans le menu du clic droit) liste les profils du dossier
avec leur description. Ceux en cours ont `◉` et leur place dans l'ordre
d'ajout : en cas de conflit, le plus grand numéro gagne. Les autres ont `○`. Un
profil désactivé, ou dont le fichier est illisible, est grisé et dit pourquoi.

En plus des [touches des popups](popups.md) :

| Touche | Effet |
| --- | --- |
| Enter, Tab, Space, un clic | Ajouter le profil sélectionné, ou le retirer |
| `l`, Right | L'ajouter |
| `h`, Left | Le retirer |
| `K` | Le monter : ajouté plus tard, il gagne sur davantage de profils |
| `J` | Le descendre |
| `c` | Copier le chemin du dossier |

## Dans la barre d'état {#in-the-status-bar}

`{profiles}` montre les profils en cours, et la condition `profiles` est vraie
tant qu'il y en a. Aucun des deux n'est dans la barre par défaut : voir [Barre
d'état](status-bar.md) pour les ajouter.

## Replays {#replays}

La sauvegarde d'une session se souvient des profils en cours : son replay les
ajoute donc à nouveau, avec les mêmes surlignages et courbes qu'à
l'enregistrement. Un profil qui n'est plus dans le dossier est sauté avec un
avertissement, et le replay tourne sans lui. Arrêter le replay rend ses profils
au lien en direct.

`--replay <path> --profile <name>` ajoute des profils par-dessus ceux de la
session.

## Les profils fournis avec maxicom {#the-profiles-that-come-with-maxicom}

Quand maxicom crée le dossier `profiles`, il y écrit deux profils :

| Profil | Contient |
| --- | --- |
| `esp32` | Les lignes de log d'ESP-IDF colorées par niveau (`E` rouge, `W` jaune, `I` bleu, `D` et `V` atténués), `Ctrl-a h` qui redémarre la carte avec RTS, `Ctrl-a H` qui lance son bootloader, une commande `usb-bootloader` pour les puces avec un port USB natif, le mode ligne au chargement (son reset en `on_open` est là, en commentaire), et à chaque crash (un panic, `abort()`, un dépassement de pile, le task watchdog, un brownout) une notification et la marque `c` sur sa ligne |
| `arduino` | Le mode ligne au chargement, et la courbe `serial-plotter` : `temp:23.4,hum:51` ou des nombres seuls, comme les lit le serial plotter de l'IDE Arduino |

Ce sont de simples fichiers : lisez-les, modifiez-les, ou copiez-en un pour
faire le vôtre. Les commandes de reset d'`esp32` pilotent RTS et DTR : laissez
donc le contrôle de flux désactivé sur son lien, et modifiez les séquences si le
circuit d'auto-reset de votre carte est différent.

### Les récupérer {#getting-them-back}

Supprimez un profil dont vous ne voulez pas : une fois le dossier créé, maxicom
n'y écrit plus jamais de lui-même, donc un profil supprimé le reste.

| Pour | Lancez |
| --- | --- |
| Réécrire ceux qui manquent, sans toucher aux autres | `maxicom --write-config` |
| Les remettre comme au départ, avec les anciens fichiers gardés en `.bak` | `maxicom --reset-config` |

Un maxicom plus récent ne change pas un profil déjà écrit : `--reset-config`
apporte sa nouvelle version.

## En désactiver un {#turning-one-off}

`enabled = false` dans un profil le désactive sans le supprimer. Un lien qui le
nomme s'ouvre sans lui, et un avertissement le dit. Seule la syntaxe de son
fichier est vérifiée : un profil à moitié modifié ne bloque donc rien. Remettez
`true`, ou supprimez la ligne, pour le réactiver.
