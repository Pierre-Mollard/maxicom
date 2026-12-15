# Liens enregistrés {#saved-links}

Un lien enregistré donne un nom à un appareil et à ses réglages de ligne. Vous
l'ouvrez avec `maxicom board`, sans taper le port ni le baud rate. Il peut
pointer vers un port série ou un [lien TCP](tcp-links.md).

Les liens enregistrés sont dans l'onglet Saved links du
[répertoire](directory.md).

## Où ils sont {#where-they-are}

Les liens enregistrés sont dans `links.toml`, dans le dossier de configuration.
Le fichier est créé au premier enregistrement. `links_path`, dans `config.toml`,
le met ailleurs.

```toml
[[link]]
name = "board"
hosts = ["laptop"]           # les machines concernées ; sans : toutes
address = "/dev/ttyUSB0"
color = "#ff8800"            # sans : une couleur de la palette, selon son port
profiles = ["board"]         # ajoutés à la configuration tant qu'il est ouvert
baud = 115200                # les réglages absents viennent de [link]
bits = 8
parity = "none"
stop_bits = 1
flow = "none"
dtr = "keep"                 # à l'ouverture : keep, on, off
rts = "keep"

[[link]]
name = "router console"
address = "tcp://192.168.1.50:4000"  # pas de réglages de ligne : c'est le pont qui les fixe
```

Un lien ne peut pas s'appeler `cli`, `api` ou `mcp` : ces mots sont réservés aux
commandes de maxicom, comme [`maxicom cli`](api.md#from-the-shell-maxicom-cli).
Un appareil dont le fichier porte un de ces noms s'ouvre avec `./cli`.

Les réglages de ligne que vous ne donnez pas prennent les valeurs de `[link]`
dans `config.toml`. `profiles` liste les [profils](profiles.md) que le lien
apporte tant qu'il est ouvert, dans l'ordre.

## Modifier dans l'application {#editing-in-the-app}

Vous avez rarement besoin de modifier le fichier à la main. Dans le répertoire :

| Touche | Ouvre le formulaire |
| --- | --- |
| `s` dans l'onglet Saved links | Rempli avec le lien en cours |
| `s` dans l'onglet Serial ports | Rempli avec le port sélectionné |
| `n` | Vide, pour un nouveau lien |
| `e` | Sur le lien sélectionné, pour le modifier |

Dans le formulaire, déplacez-vous entre les champs et changez les bits, la
parité, les bits de stop, le contrôle de flux et [DTR et RTS à
l'ouverture](links.md#dtr-and-rts-on-open) avec les [touches des
popups](popups.md). Enter enregistre, et Esc revient au répertoire. Une adresse
TCP raw ou telnet grise les réglages de ligne, car c'est son pont qui les fixe.

`x` ou `Del`, dans le répertoire, supprime le lien sélectionné, après une
confirmation.

Sur la [ligne de commande](command-line.md#saved-links), `link-save [name]` et
`link-delete <name>` font la même chose.

### Comment le fichier est écrit {#how-a-save-writes-the-file}

Avant d'enregistrer, maxicom relit `links.toml`, au cas où un autre maxicom
l'aurait changé, puis l'écrit en entier. Les commentaires du fichier sont
perdus.

Si le lien que vous modifiez ou supprimez a changé dans le fichier entre-temps,
le changement est refusé.

`Ctrl-a r` recharge le fichier après une modification à la main.

## Un fichier pour plusieurs machines {#one-file-for-several-machines}

Avec `hosts`, un seul `links.toml`, par exemple sur un partage réseau, peut
servir à plusieurs machines. Chaque machine voit les liens qui citent son
hostname (majuscules ou minuscules), plus les liens sans `hosts`.

Quand vous enregistrez depuis l'application :

- un port série est pour cette machine seulement, car un chemin appartient à une
  machine ;
- un lien TCP est pour toutes les machines, avec ses réglages de ligne si c'est
  un lien `rfc2217://`.

Deux liens peuvent avoir le même nom, tant qu'aucune machine ne voit les deux.
`maxicom board` peut donc ouvrir `/dev/ttyUSB0` sur une machine et `COM3` sur
une autre.

## Comment un lien enregistré s'affiche {#how-a-saved-link-shows}

maxicom appelle un lien enregistré par son nom :

- dans la barre d'état (`{port}`) ;
- dans les notifications et les popups du lien, suivi de son adresse :
  `board (/dev/ttyUSB0)`.

## Sa couleur {#its-color}

Chaque lien a une couleur. On la voit sur son nom dans l'onglet Saved links, sur
ses sessions dans la [liste des sessions](capture.md#session-browser), et dans
la barre d'état partout où un style utilise [`link`](status-bar.md).

Sans `color`, le lien reçoit une des couleurs `links` de la [palette](theme.md),
choisie selon son port. Si vous en donnez une, elle s'écrit comme dans
`theme.toml` : un nom (`red`), un numéro de la palette 256 couleurs (`75`) ou
une valeur hexa (`#ff8800`). Le formulaire montre un échantillon pendant que
vous tapez.

La liste des sessions cherche la couleur à son ouverture : changer la couleur
d'un lien change donc aussi celle de ses sessions passées, et supprimer le lien
leur rend celle de la palette. Les sessions enregistrées sur une autre machine
gardent celle de la palette, car le même chemin peut y être un autre appareil.

## Quand le fichier ne se charge pas {#when-the-file-doesnt-load}

Si `links.toml` contient une erreur (une mauvaise adresse, un nom utilisé deux
fois sur une machine, un champ mal écrit), l'onglet Saved links dit pourquoi. Le
reste de l'application marche normalement.

Un fichier que maxicom n'arrive pas à lire n'est jamais écrasé.
