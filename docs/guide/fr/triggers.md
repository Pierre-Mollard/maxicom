# Triggers {#triggers}

Un trigger lance une ligne de commande dès qu'un texte donné arrive. Utilisez-en
un pour arrêter l'autoboot de U-Boot avec un espace quand il affiche
`Hit any key to stop autoboot`, ou pour répondre à un prompt de login avec un
nom d'utilisateur.

## Le fichier {#the-file}

Les triggers sont dans `triggers.toml`, une table par trigger, qui lui donne son
nom. Le fichier par défaut contient ces trois-là, désarmés :

```toml
[u-boot]
match = "Hit any key to stop autoboot"
run = "send ' '"

[login]
match = "login: "
run = 'send root\r'
rearm = true

[panic]
match = "Kernel panic"
run = 'notify error "the board panicked"'
rearm = true
silent = true
```

| Champ | Signification |
| --- | --- |
| `match` | Le texte à attendre. Il accepte les échappements de la ligne de commande : `'\x1b[7mBoot menu'`. |
| `run` | La [ligne de commande](command-line.md) à lancer. Elle tourne à côté de vos propres lignes, pas après elles, voir [Attendre et arrêter](command-line.md#waiting-and-stopping) |
| `rearm` | `true` garde le trigger armé après son déclenchement |
| `armed` | `true` l'arme au démarrage |
| `silent` | `true` le déclenche sans notification, voir [Afficher une notification](#raising-a-notification) |
| `mark` | Une lettre de [marque](marks.md), de `a` à `z`, posée sur la ligne où le texte est arrivé, voir [Marquer la ligne](#marking-the-line) |

`triggers_path`, dans `config.toml`, désigne un autre fichier.

`run` ne peut pas contenir une commande qui a besoin de vous : une qui ouvre un
popup ou un mode (`settings`, `record`, `search`, le mode copie...), ou `mark`
et `jump-mark` sans leur lettre, qui prendraient votre prochaine touche. Elle
arrête la ligne du trigger avec une erreur qui le dit. `marks`, `triggers`,
`notifications`, `clients`, `profiles`, `help`, `sessions` et `directory` sont
acceptés : ils n'ouvrent pas de popup ici, voir [Les popups qui
répondent](command-line.md#popups-that-answer).

### Afficher une notification {#raising-a-notification}

`run` peut aussi juste vous prévenir, avec `notify`, sans rien envoyer à
l'appareil. C'est ce que fait le trigger `panic` du fichier par défaut, à chaque
fois grâce à `rearm` :

```toml
[panic]
match = "Kernel panic"
run = 'notify error "the board panicked"'
rearm = true
silent = true
```

`silent = true` supprime la notification du trigger lui-même : l'erreur est
alors la seule notification. Armez-le avec `Ctrl-a T`, `trigger on panic`, ou
`armed = true`.

### Marquer la ligne {#marking-the-line}

`mark = "c"` pose la marque `c` sur la ligne où le texte est arrivé, pour y
revenir plus tard : `Ctrl-a '` puis `c`, ou `jump-mark c`. À chaque
déclenchement, la marque se déplace sur la nouvelle ligne : avec `rearm`, c'est
donc toujours la dernière.

```toml
[panic]
match = "Kernel panic"
run = 'notify error "the board panicked"'
mark = "c"
rearm = true
silent = true
```

La marque va sur la ligne où le texte se termine, même si d'autres lignes sont
arrivées dans la même lecture. Une ligne encore en train d'arriver la reçoit
aussi : le [popup des marques](marks.md#the-marks-popup) la liste une fois la
ligne complète. Les deux vues reçoivent la marque quand les deux reçoivent les
données : elle est donc là en mode ligne et en mode terminal.

Lancer `mark c` depuis `run` n'est pas la même chose : la marque va là où la
commande `mark` la met, sur la dernière ligne complète, qui est peut-être déjà
une ligne suivante.

## Comment le texte est cherché {#how-matching-works}

`match` est cherché dans les octets reçus au fur et à mesure, pas dans des
lignes entières. C'est important pour U-Boot, qui redessine son compte à rebours
sur la même ligne. Le texte est trouvé même s'il est réparti sur deux lectures.

Seuls les octets en direct déclenchent un trigger : jamais un replay, une
session restaurée, ni ce qui est arrivé pendant que la question de restauration
était ouverte.

## Armé et désarmé {#armed-and-disarmed}

Un trigger ne se déclenche que s'il est armé, et une seule fois : il se désarme
juste après, pour que le boot suivant se passe normalement. `rearm = true` le
garde armé.

Les triggers démarrent désarmés, sauf s'ils ont `armed = true`.

Quand l'un se déclenche, une notification le dit, `Trigger u-boot: send ' '`,
sauf s'il a `silent = true`.

## Le compteur {#counting}

Chaque trigger compte ses déclenchements, même les silencieux. La [liste des
triggers](#the-trigger-browser) montre ce nombre au bout de sa ligne, et sur le
côté dans `Fired`.

Les compteurs continuent quand le lien se reconnecte, quand vous rattachez, et
quand le fichier ou un profil est rechargé. Ils repartent de zéro quand vous
changez d'appareil. `trigger reset` les remet à zéro, ou `trigger reset <name>`
un seul d'entre eux.

## La liste des triggers {#the-trigger-browser}

`Ctrl-a T` (ou Triggers dans le menu du clic droit) liste les triggers avec leur
état, `◎` armé et `○` désarmé, et le nombre de déclenchements de chacun. La
règle du trigger sélectionné s'affiche sur le côté, avec sa marque, son compteur
et d'où elle vient.

![La liste des triggers : login armé, la règle u-boot sélectionnée sur le côté](../images/triggers.png)

En plus des [touches des popups](popups.md) :

| Touche | Effet |
| --- | --- |
| Enter, Tab, Space, un clic | Armer ou désarmer le trigger sélectionné |
| `l`, Right | L'armer |
| `h`, Left | Le désarmer |
| `a` | Tous à la fois : armés si aucun ne l'est, sinon tous désarmés |
| `c` | Copier le chemin du fichier |

## Autres façons de les armer {#other-ways-to-arm-them}

| Touche ou commande | Effet |
| --- | --- |
| `Ctrl-a U` | Arme ou désarme `u-boot` |
| `toggle-triggers` | Les arme ou les désarme tous (pas de touche par défaut) |
| `trigger on\|off\|toggle [name]` | Arme, désarme ou inverse tous les triggers, ou celui nommé |
| `trigger reset [name]` | Remet les compteurs à zéro, ou celui du trigger nommé |
| `trigger add <name> <match> <run> [options]` | Ajoute un trigger jusqu'à ce que vous quittiez, voir [Ajouter des triggers pendant l'exécution](#adding-triggers-at-runtime) |
| `trigger remove <name>` | Retire un trigger ajouté |

Comme `trigger` est une commande, une seule touche peut armer un trigger et
redémarrer la carte :

```text
trigger on u-boot; dtr off; rts on; rts off
```

## Ajouter des triggers pendant l'exécution {#adding-triggers-at-runtime}

`trigger add` crée un trigger sans toucher à `triggers.toml`. Un test ou un
programme connecté avec l'[API](api.md) ou [MCP](mcp.md) peut ainsi préparer les
triggers dont il a besoin, même en SSH ou sur le maxicom d'un autre
utilisateur :

```text
trigger add reset "resetting ..." 'notify info "board reset"' rearm silent mark=c
```

Il prend un nom, le texte à chercher et la ligne de commande à lancer, puis ces
options, au choix :

| Option | Signification |
| --- | --- |
| `rearm` | Reste armé après son déclenchement, comme `rearm = true` |
| `silent` | Se déclenche sans notification, comme `silent = true` |
| `mark=<letter>` | Pose cette [marque](marks.md) sur la ligne trouvée, comme `mark = "c"` |
| `disarmed` | Démarre désarmé : un trigger ajouté est armé par défaut |

Mettez la ligne de commande entre guillemets simples : ils gardent tels quels
ses propres guillemets doubles et ses `;`. Le texte à chercher accepte les
échappements de la ligne de commande entre guillemets doubles,
`"\x1b[7mBoot menu"`, et aucun entre guillemets simples.

La règle est vérifiée comme celles du fichier, et une erreur dit ce qui ne va
pas. Un nom déjà pris par un trigger du fichier ou d'un profil est refusé.
Ajouter un nom que vous avez déjà ajouté remplace ce trigger, et son compteur
repart de zéro.

Un trigger ajouté dure jusqu'à ce que vous quittiez. Il n'est jamais écrit dans
un fichier, et il reste après un rechargement de la configuration ou un
changement de profil, même si le fichier reçoit un trigger du même nom : c'est
l'ajouté qui gagne. Les triggers d'un programme restent aussi après sa
déconnexion.

`trigger remove <name>` retire un trigger ajouté. Un trigger du fichier ne peut
pas être retiré : `trigger off <name>` le désarme.

Dans la [liste des triggers](#the-trigger-browser), `From` dit d'où vient
chacun : le fichier ou un profil, `trigger add`, ou le programme qui l'a ajouté,
dans la couleur de l'API. La valeur `triggers` le donne dans `from` : `config`,
`user` ou `client`, avec le nom du programme dans `client`.

### Ce qu'un programme peut ajouter {#what-a-program-may-add}

Un trigger ajouté lance sa ligne de commande plus tard, tout seul. Un programme
a donc besoin de l'accès que demande cette ligne : un trigger qui envoie à
l'appareil demande `device`, un qui n'appelle que `notify` demande `control`.
Voir [Permissions](api.md#permissions). En retirer un demande `control`.

## Dans la barre d'état {#in-the-status-bar}

`◎ 2` s'affiche tant que deux triggers sont armés ; un clic ouvre la liste.

Dans votre propre modèle de [barre d'état](status-bar.md) :

- `{trigger_count}` est le nombre de triggers armés ;
- `{trigger_names}` leurs noms (le premier et le nombre des autres quand la
  barre est courte) ;
- `armed` est la condition.

## Erreurs et rechargements {#errors-and-reloads}

Une règle illisible (un `match` vide, une commande inconnue, un champ mal écrit)
empêche le fichier de se charger, et maxicom la nomme. À un rechargement, les
triggers en cours restent alors en place.

Un rechargement réussi applique le fichier, mais un trigger que vous avez armé
ou désarmé pendant que maxicom tourne le reste, sauf si vous avez changé sa
ligne `armed` dans le fichier : c'est alors le fichier qui gagne. Son compteur
et son dernier déclenchement restent aussi. Un changement de profil les garde de
la même façon. Les triggers ajoutés avec `trigger add` restent tels quels.
