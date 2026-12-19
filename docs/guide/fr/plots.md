# Courbes {#plots}

Une courbe (plot) trace en direct les nombres que votre appareil affiche, à côté
du texte. Si votre firmware affiche `temp=23.4 hum=51` chaque seconde, une
courbe dessine `temp` et `hum` comme deux lignes, avec leur dernière valeur, la
plus basse et la plus haute.

![La boucle PID d'un chauffage : le log en haut, la consigne, la température et la sortie du chauffage en courbes dessous](../images/plots.png)

La courbe s'affiche dans son propre panneau, en bas par défaut : elle peut donc
cohabiter avec le [panneau des octets bruts](raw-side-panel.md) à droite. Elle
ne fait que lire ce qui arrive. Elle n'envoie jamais rien, et ne change ni
l'historique, ni les enregistrements, ni les sauvegardes de session.

## Afficher une courbe {#showing-a-plot}

Les courbes sont définies dans `plots.toml`, chacune avec un nom. Le fichier par
défaut en contient quatre, décrites dans [Les courbes par
défaut](#the-default-plots).

| Touche ou commande | Effet |
| --- | --- |
| `Ctrl-a g`, `plot` | Montre la courbe suivante, dans l'ordre du fichier ; rien après la dernière |
| `plot <name>` | Montre cette courbe. Les noms se complètent. |
| `plot off` | Cache la courbe |
| `plot-next` / `plot-prev` | La courbe suivante / précédente, de la dernière à la première ; jamais cachée (pas de touche par défaut) |
| `V` dans le popup des réglages | La courbe suivante, comme `Ctrl-a g` |

Le nom de la courbe est sur la première rangée du panneau, sous la ligne qui le
sépare du reste. Un clic sur le `◀` ou le `▶` autour du nom montre la courbe
précédente ou suivante, et un clic sur le `✕` au bout de la rangée la ferme,
comme Close plot dans le [menu du clic
droit](copy-mode-and-mouse.md#right-click-menu).

Pour démarrer avec une courbe affichée, donnez son nom :

- avec `--plot <name>` sur la ligne de commande ;
- ou avec `plot = "<name>"` en haut de `config.toml`.

Un nom absent de `plots.toml` est signalé, et rien ne s'affiche. Les deux ne
sont lus qu'au démarrage : un rechargement ne change pas la courbe en cours.

Rien n'est analysé tant qu'aucune courbe n'est affichée : une courbe ne coûte
donc rien tant que vous n'en choisissez pas.

## Le fichier {#the-file}

Chaque table de `plots.toml` est une courbe, qui porte le nom de sa table :

```toml
[key-value]
separator = "="
window = "30s"
```

| Champ | Défaut | Signification |
| --- | --- | --- |
| `separator` | `"="` | Le texte entre une clé et sa valeur : `=`, `:`, `->`, `=>`, n'importe quoi |
| `keys` | toutes les clés | Seulement ces séries, dans cet ordre : `keys = ["temp", "hum"]` |
| `columns` | `false` | Une ligne de nombres seuls donne les séries `1`, `2`, `3`... |
| `line_contains` | toutes les lignes | Ne lit que les lignes avec ce texte : `line_contains = "PID"` |
| `window` | `"30s"` | L'axe X : une durée, ou un nombre d'échantillons. Voir [L'axe X](#the-x-axis). |
| `min`, `max` | automatique | Un axe Y fixe. Voir [L'axe Y](#the-y-axis). |
| `colors` | les couleurs des liens | Une couleur par série : `colors = { temp = "Red", hum = "#00A0FF" }` |

`plots_path`, dans `config.toml`, désigne un autre fichier. `Ctrl-a r` le
recharge.

Une courbe ne peut pas s'appeler `off`, car `plot off` cache la courbe.

## Lire les nombres {#reading-the-numbers}

Une ligne est lue une fois complète, à son CR ou LF. Chaque paire est une clé,
le séparateur, puis un nombre :

| L'appareil affiche | Avec `separator` | La courbe lit |
| --- | --- | --- |
| `temp=23.4 hum=51` | `"="` | `temp` 23.4, `hum` 51 |
| `temp = 23.4, hum = 51` | `"="` | Pareil : les espaces autour du séparateur ne gênent pas |
| `I (4125) app: temp:21.4C hum:48%` | `":"` | `temp` 21.4, `hum` 48 : une unité collée après le nombre est ignorée |
| `err -> -1.5e3` | `"->"` | `err` -1500 |
| `mode=auto rssi=-67` | `"="` | `rssi` -67 : `auto` n'est pas un nombre, le reste de la ligne est lu quand même |

Plus précisément :

- La clé est le mot juste avant le séparateur : lettres, chiffres, `_` et `.`.
  Dans `[pid]err=5`, la clé est `err`.
- Le nombre peut avoir un signe, des décimales et un exposant. L'hexa comme
  `0x1F` n'est pas lu.
- Quand une clé apparaît deux fois dans une ligne, c'est la première qui compte.
- Les octets sont décodés avec
  l'[encodage](encoding-and-newlines.md#text-encoding) en cours.

### Nombres seuls {#bare-numbers}

Avec `columns = true`, une ligne faite seulement de nombres, séparés par des
virgules, des espaces ou des tabulations, donne une série par colonne, nommées
`1`, `2`, `3`... : `23.4, 51` ou `23.4 51`. Une unité n'y est pas permise : la
ligne est alors lue comme des paires.

C'est le format des serial plotters, qui acceptent aussi `temp:23.4,hum:51` : la
courbe `serial-plotter` du [profil `arduino`](extras.md#arduino) lit les deux.

### Seulement certaines lignes {#only-some-lines}

`line_contains` saute toutes les lignes qui ne contiennent pas son texte, ce qui
aide quand plusieurs modules affichent les mêmes clés. Le texte est comparé tel
quel, majuscules comprises.

### Les séries {#the-series}

Sans `keys`, chaque nouvelle clé trouvée fait une nouvelle série, jusqu'à 8.
Avec `keys`, la courbe a ces séries dès le départ, dans cet ordre, et ignore les
autres clés. Une colonne de nombres seuls porte son numéro : `keys = ["2"]` ne
garde donc que la deuxième colonne.

## L'axe X {#the-x-axis}

`window` choisit ce qu'est l'axe X :

| `window` | L'axe X |
| --- | --- |
| Une durée : `"30s"`, `"2m"` | Le temps. La courbe montre les 30 dernières secondes, chaque point à l'heure d'arrivée de sa ligne. |
| Un nombre : `500` | Les échantillons. La courbe montre les 500 dernières lignes qui ont donné un nombre, comme les serial plotters. |

L'axe est gradué de `-30s` (ou `-500 samples`) à `now`, avec le milieu de la
fenêtre (`-15s`) si le panneau est assez large. Une fenêtre pas encore pleine se
remplit par la droite.

Dans un replay, le temps est celui où le replay joue la ligne.

## L'axe Y {#the-y-axis}

Sans `min` ni `max`, l'axe Y s'adapte aux valeurs affichées, avec un peu de
marge pour que les courbes ne longent pas les bords ; il ne dépasse pas 0 quand
les valeurs restent du même côté. Avec les deux, il est fixe. Avec un seul, ce
côté est fixe et l'autre s'adapte. Une ligne plate a un peu de marge autour
d'elle.

Les graduations sont des valeurs rondes (`0`, `25`, `50`…), plus nombreuses sur
un panneau plus haut.

Toutes les séries partagent un seul axe Y. Des séries d'échelles très
différentes s'écrasent : une température entre 20 et 25 à côté d'une charge de 0
à 100 semble plate. Donnez à la courbe un `min` et un `max` adaptés à la série
que vous regardez le plus, ou séparez-les en deux courbes, chacune avec ses
`keys`.

## Le graphique {#the-chart}

Chaque série est une ligne en points braille, dans sa couleur : celle de
`colors`, sinon la suivante parmi les couleurs des liens du thème. Les
[couleurs](theme.md#colors) s'écrivent comme dans le thème.

La légende, en haut à gauche, montre chaque série dans sa couleur avec sa
dernière valeur affichée, sa plus basse `↓` et sa plus haute `↑`, une ligne
chacune. Les courbes restent visibles autour. Elle disparaît quand le panneau
est trop petit.

Avant l'arrivée d'un nombre, le panneau dit quel format il attend.

## Figer le graphique {#freezing-the-chart}

`Ctrl-a G` (`plot-freeze`) fige le graphique, pour le lire pendant que les
données continuent. `frozen` s'affiche après le nom de la courbe et ses boutons.
La courbe collecte toujours ce qui arrive : `Ctrl-a G` à nouveau revient au
présent, avec tout ce qui a été reçu entre-temps.

## Lire les valeurs depuis un script {#reading-the-values-from-a-script}

`plots` donne les courbes de `plots.toml` par leur nom (`plots`) et celle
affichée (`shown`, `none` s'il n'y en a pas). Si une est affichée, il donne
aussi `frozen` et ses `series`, chacune avec son `name` et sa valeur `last`,
absente avant son premier nombre. Ce sont les valeurs en direct, même si le
graphique est figé :

```text
plots: key-value, sensors, tagged
shown: key-value
frozen: false
series:
  name: temp
  last: 25.5
```

Un programme les lit avec l'[API](api.md), `last` étant un nombre JSON.

## Quand la courbe repart de zéro {#when-the-plot-starts-over}

La courbe se vide quand vous changez d'appareil, quand un replay démarre ou
recommence, et quand un replay s'arrête et que le lien en direct revient. Elle
reste affichée.

Ce qu'elle lit :

- les données en direct ;
- un replay, pendant qu'il joue ;
- pas une session restaurée : ses lignes arriveraient avec de vieilles heures.

## Taille et position {#size-and-position}

La courbe a sa propre place, séparée de celle du panneau des octets bruts : un
graphique se lit le long du temps, donc il se met en bas, sur toute la largeur.
Avec le panneau des octets bruts à droite, les deux s'affichent : les octets à
côté du texte, la courbe sous les deux. Réglée du même côté, la courbe prend la
place du panneau des octets bruts tant qu'elle est affichée.

| Réglage de `[plot_side]` | Défaut | Effet |
| --- | --- | --- |
| `orientation` | `"bottom"` | Où elle se met : `bottom` ou `right` |
| `split_percent` | `35` | La part de la place qu'elle prend, de 10 à 85 |

Faites glisser la bordure de la courbe pour la redimensionner, comme pour le
panneau des octets bruts. Tant qu'une courbe est affichée, les touches de
[Taille et position](raw-side-panel.md#size-and-position) redimensionnent la
courbe, et le panneau des octets bruts garde sa taille.

La barre de défilement de l'historique reste à côté de l'historique : au-dessus
d'une courbe en bas, et dans la dernière colonne de l'historique à côté d'une
courbe à droite.

Le panneau a besoin de 50 colonnes à droite, ou de 12 rangées en bas. Quand la
place manque, une notification le dit et le panneau est caché. Si les deux sont
affichés, c'est le panneau des octets bruts qui disparaît d'abord.

## Dans la barre d'état {#in-the-status-bar}

`∿ pid` montre la courbe affichée, dans la couleur d'avertissement quand elle
est figée. Un clic dessus fige ou libère le graphique.

Dans votre propre modèle de [barre d'état](status-bar.md) :

- `{plot}` est le nom de la courbe, vide quand aucune n'est affichée ;
- `plot` est la condition « une courbe est affichée », et `frozen` « le
  graphique est figé ».

## Les courbes par défaut {#the-default-plots}

| Courbe | Lit | Montre les champs |
| --- | --- | --- |
| `key-value` | Chaque paire `key=value` de chaque ligne, sur 30 s | `separator`, un `window` en durée |
| `sensors` | `temp` et `hum` seulement, de 0 à 100, sur 5 minutes | `keys`, `min` / `max`, `colors` |
| `tagged` | Seulement les lignes avec `[plot]`, comme `[plot] err=-1.5 out=40` | `line_contains` |

Le profil `arduino`, un des [Extras](extras.md#arduino), y ajoute
`serial-plotter` : `temp:23.4,hum:51` ou des nombres seuls `23.4 51`, les 500
derniers échantillons, avec `columns` et un `window` en nombre. Une fois son
fichier dans votre dossier `profiles`, un lien l'obtient avec
`profiles = ["arduino"]` dans `links.toml`.

Une façon rapide de tracer une courbe depuis votre firmware est d'afficher une
ligne avec une étiquette :

```c
printf("[plot] err=%.2f out=%d\n", err, out);
```

## Limites {#limits}

- Une série garde 50 000 points au plus, quelle que soit sa fenêtre.
- Une ligne de plus de 4096 octets est sautée.
- Une clé est un mot : une clé entre guillemets comme `"temp": 23.4` n'est pas
  lue.

## Erreurs et rechargements {#errors-and-reloads}

Une courbe qui ne peut rien dessiner empêche le fichier de se charger, et
maxicom la nomme : un `separator` ou un `line_contains` vide, un `window` à 0,
un `min` qui n'est pas sous `max`, plus de 8 `keys`. Un champ mal écrit est
signalé par un avertissement, et prend sa valeur par défaut.

À un rechargement, la courbe affichée garde ses points si sa définition n'a pas
changé. Si elle a changé, la courbe repart de zéro. Si elle n'est plus dans le
fichier, la courbe disparaît et une notification le dit.
