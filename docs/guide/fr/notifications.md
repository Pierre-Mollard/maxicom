# Notifications {#notifications}

Les notifications sont de courts messages qui s'empilent en haut à droite et
disparaissent après quelques secondes.

## Combien de temps elles restent {#how-long-they-stay}

Une notification reste le temps de la lire : 2 secondes, plus une seconde tous
les 20 caractères. Une courte comme « Text copied » disparaît en moins de 3
secondes, une ligne avec le chemin d'un fichier reste environ 4 secondes.

Un avertissement reste au moins 4 secondes et une erreur au moins 6, même
courts, et aucune ne reste plus de 10 secondes. Cliquez dessus pour la fermer
plus tôt.

Le temps compte à partir du premier affichage : une notification qui ne peut pas
encore s'afficher, sur un écran trop petit, vous attend au lieu de passer
inaperçue.

## Quand il en arrive beaucoup {#when-many-come-at-once}

Quatre notifications s'affichent au plus. Une nouvelle prend alors la place de
l'info ou du succès le plus ancien ; un avertissement ne part que s'il n'en
reste plus, et une erreur seulement si les quatre sont des erreurs. Une rafale
de messages ne peut donc pas chasser une erreur que vous n'avez pas lue.

Le même message reçu pendant qu'il est affiché n'ajoute pas de boîte : son temps
repart et son titre le compte, `Warning ×2`.

## Une boîte par activité {#one-box-per-activity}

Les messages d'un transfert de fichier se suivent dans une seule notification au
lieu de s'empiler : attente, puis chaque fichier reçu, puis fini ou arrêté. Ceux
du lien font pareil : connexion puis connecté, perdu puis reconnecté, détaché
puis rattaché. Chaque nouveau message prend la place dans la boîte et relance
son temps.

Ce que vous parcourez d'un appui à l'autre marche de la même façon : changer de
valeur n'empile donc pas une boîte par appui :

- les copies : la dernière dit ce qui a été copié ;
- la [courbe](plots.md) : affichée, changée, figée, cachée ;
- chaque réglage que vous faites défiler (la vue du panneau des octets bruts,
  l'encodage, le mode d'affichage, Add CR...) : sa boîte montre sa dernière
  valeur. Deux réglages différents ont toujours deux boîtes.

Chaque programme de l'[API](api.md#connecting-and-leaving) a aussi sa boîte, à
son nom : un script qui se connecte sans arrêt compte `×N` dans une seule boîte.
Les notifications de l'API, celles-ci et les siennes (à l'écoute, arrêtée,
programmes déconnectés), ont une bordure dans la couleur `api` du thème, et leur
titre dit toujours leur niveau.

## Vos propres notifications {#your-own-notifications}

La commande `notify` en affiche une à vous, au niveau que vous choisissez :

```text
notify success "flash done, power-cycle the board"
```

Depuis un [trigger](triggers.md#raising-a-notification) ou une touche liée à une
ligne de commande, elle vous prévient de quelque chose que l'appareil a affiché.
Voir [Ligne de commande](command-line.md#notifications).

## Les fermer {#closing-them}

| Pour fermer | Faites |
| --- | --- |
| Une notification | Cliquez n'importe où dessus. Par-dessus un popup, le popup reste ouvert. |
| Celle du haut | `Ctrl-a n` |
| Toutes | `Ctrl-a N` |

## Les relire {#reading-them-again}

maxicom garde ce que les notifications ont dit : vous pouvez donc en relire une
qui est passée trop vite. Tapez `notifications` sur la [ligne de
commande](command-line.md#notifications) pour ouvrir la liste.

Aucune touche ne l'ouvre par défaut. Si vous l'utilisez souvent, donnez-lui-en
une dans `keymap.toml`, par exemple `Ctrl-a H` :

```toml
[prefixed]
H = "notifications"
```

### Le popup des notifications {#the-notifications-popup}

Chaque ligne montre l'icône du niveau, l'heure et le texte. La plus récente est
en bas, et elle est sélectionnée à l'ouverture. Un texte trop long pour sa ligne
est coupé avec `…`, et s'affiche en entier sous la liste quand vous sélectionnez
sa ligne.

En plus des [touches des popups](popups.md) :

| Touche | Effet |
| --- | --- |
| Enter, `c` | Copie le texte sélectionné |

Un clic sélectionne une ligne, et le bouton Copy la copie aussi. La liste est
celle du moment où le popup s'est ouvert : une notification arrivée pendant
qu'il est ouvert y sera la prochaine fois.

### Ce qui est gardé {#what-is-kept}

La liste garde chaque message une fois :

- un message répété pendant que sa boîte est affichée, compté `×2` dans son
  titre, n'est pas ajouté à nouveau ;
- dans une boîte qui suit une activité, comme un transfert de fichier ou le
  lien, chaque nouveau message est ajouté ;
- un message n'est jamais ajouté deux fois de suite, même depuis une autre
  boîte.

Un message qui revient après la disparition de sa boîte est ajouté à nouveau,
avec sa nouvelle heure. La liste garde les 500 derniers.

### Dans le dossier de la session {#in-the-sessions-folder}

Les mêmes lignes vont dans un fichier `.notices` du [dossier de la sauvegarde de
session](capture.md#the-files-of-a-session) : vous pouvez donc les lire après
avoir quitté maxicom :

```text
14:02:31 warn    Stopped sending fw.bin at 42%: no answer
14:02:35 info    Reconnected to /dev/ttyUSB0
```

Le fichier commence avec la première notification. Pendant un replay, les lignes
vont dans la session que le replay a mise de côté. Sans sauvegarde de session,
il n'y a pas de fichier, mais le popup marche toujours.

## Niveaux {#levels}

Chaque niveau a sa couleur dans la section `[notification]` du thème, et
`border` est leur cadre.

| Niveau | Par exemple |
| --- | --- |
| `info` | Un réglage changé, un trigger déclenché |
| `success` | Du texte copié, un fichier enregistré |
| `warn` | Le port détaché, un enregistrement arrêté |
| `error` | Une commande refusée, un fichier qui ne s'est pas ouvert |

Les erreurs que vous devez lire en entier, comme un fichier de configuration qui
ne se charge pas ou un rechargement raté, ouvrent plutôt un popup avec les
détails. Esc ou Enter le ferme.
