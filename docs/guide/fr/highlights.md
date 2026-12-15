# Surlignages {#highlights}

Les surlignages colorent des mots du texte reçu partout où ils apparaissent,
dans les deux modes. Un `ERROR` en rouge ressort dans un log qui défile. Ils
peuvent aussi colorer des [lignes entières](#whole-lines), selon la façon dont
elles commencent.

Ils sont dans `highlights.toml`, dans le dossier de configuration, ou là où
`highlights_path`, dans `config.toml`, l'indique. `Ctrl-a r` applique un
changement.

## Le fichier {#the-file}

Voici le fichier par défaut :

```toml
INFO = "Cyan" # un mot seul : sa couleur


# Un groupe : chaque mot de words dans ce style, sans tenir compte de la casse, mots entiers seulement
[errors]
words = ["ERROR", "ERR", "FAIL", "FAILED", "FAILURE", "FATAL", "PANIC"]
ignore_case = true
whole_word = true
fg = "White"
bg = "Red"
bold = true

[warnings]
words = ["WARN", "WARNING"]
ignore_case = true
whole_word = true
fg = "Yellow"
bold = true

[ok]
words = ["OK", "SUCCESS", "PASS", "PASSED"]
ignore_case = true
whole_word = true
fg = "Green"


# Un mot seul avec un style : une table sans words donne le style à son propre nom
[TIMEOUT]
fg = "Magenta"
bold = true
```

Chaque table avec `words` est un groupe : chaque mot de sa liste `words` reçoit
le style du groupe. Le nom de la table est à vous, il n'est pas cherché. Le
style s'écrit comme dans le [thème](theme.md#writing-an-entry) : `fg`, `bg`,
`bold` et les autres clés, à côté de `words`.

## Un mot seul {#a-word-on-its-own}

Un mot peut aussi être une clé à lui seul, comme `INFO` et `TIMEOUT` dans le
fichier par défaut. Donnez-lui une couleur, ou une table de style sans `words` :
le nom de la table est alors le mot coloré.

```toml
READY = "Green"           # un mot = sa couleur

[ERROR]                   # une table sans words = un style pour son nom
fg = "White"
bg = "Red"
bold = true
```

Mettez entre guillemets une clé qui contient des espaces ou des symboles :

```toml
"Guru Meditation" = "LightRed"
```

Une table sans `words` accepte aussi `ignore_case` et `whole_word`.

## Comment un mot est trouvé {#how-matching-works}

Par défaut, un mot est trouvé exactement comme il est écrit, et aussi à
l'intérieur d'autres mots : `ERROR` ne correspond pas à `error`, mais s'allume
dans `ERRORS`. Deux clés changent cela, pour un groupe ou un mot :

| Clé | Défaut | Avec `true` |
| --- | --- | --- |
| `ignore_case` | `false` | Toutes les casses : `error`, `Error` et `ERROR`, y compris les lettres hors ASCII (`échec` trouve `ÉCHEC`) |
| `whole_word` | `false` | Seulement sans lettre, chiffre ou `_` juste avant ou après : `OK` ne s'allume pas dans `token` ou `NOT_OK` |

Les mots sont cherchés dans chaque ligne reçue, pas dans les rangées de l'écran.
Un mot coupé sur deux rangées est allumé sur les deux, et un mot coupé par le
bord de la vue pendant un pan est allumé sur sa partie visible, si le mot entier
correspond. En mode ligne, la colonne des heures et le repère de la ligne ne
sont jamais concernés.

En mode terminal, une ligne que l'appareil a coupée sur plusieurs rangées est
aussi lue comme une seule ligne. Une ligne qui commence au-dessus des rangées de
l'écran (quand vous êtes remonté assez loin) est lue à partir de sa première
rangée visible.

Les surlignages sont dessinés par-dessus les couleurs de l'appareil. Les
résultats de recherche et la sélection de copie sont dessinés par-dessus les
surlignages.

## Lignes entières {#whole-lines}

Une table avec `line_start` à la place de `words` colore des lignes entières :
chaque ligne qui commence par un de ses textes reçoit le style de la table, sur
toutes les rangées qu'elle occupe. Cela convient aux logs dont chaque ligne
commence par son niveau :

```toml
[error-lines]
line_start = ["ERROR:", "[E]"]
fg = "Red"

[warning-lines]
line_start = ["WARN:", "[W]"]
fg = "Yellow"
```

Le texte doit être au tout début de la ligne : `  ERROR:` avec des espaces
devant ne correspond pas. Ajoutez les espaces au texte si vos lignes en ont.
`ignore_case` marche comme pour les mots ; `whole_word` ne s'applique pas, et
une table ne peut pas avoir à la fois `words` et `line_start` : maxicom refuse
le fichier.

Un fond (`bg`) couvre le texte de la ligne, pas la colonne des heures ni la fin
vide de la rangée. Le style se pose sur les couleurs envoyées par l'appareil :
ce qu'il ne donne pas, souvent le fond, reste. Les codes couleur de l'appareil
ne comptent pas comme le début de la ligne, sauf dans l'affichage `raw` du mode
ligne, qui les montre : une ligne colorée y commence par `^[` et la règle ne
correspond pas.

Le fichier par défaut n'utilise pas `line_start` : aucun appareil ne voit donc
ses lignes colorées par surprise. Son en-tête contient l'exemple `error-lines` à
copier.

## Quand des surlignages se chevauchent {#when-highlights-overlap}

Les entrées s'appliquent dans l'ordre du fichier, une suivante se dessinant
par-dessus une précédente. Avec `FAIL` en rouge d'abord et `FAILED` en jaune
ensuite, `FAILED` est jaune.

Les entrées de lignes entières s'appliquent en premier, où qu'elles soient dans
le fichier : les mots sont donc dessinés par-dessus une ligne colorée, et un
`ERROR` y garde son propre style.

Les mots écrits `WORD = "color"` vont en haut du fichier, avant toute table : en
TOML, une clé placée sous une table appartient à cette table. Ils passent donc
toujours en premier, et une table peut être dessinée par-dessus.

## Erreurs {#errors}

Un fichier illisible arrête maxicom au démarrage. À un rechargement, les
surlignages en cours restent.
