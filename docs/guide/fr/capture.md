# Capture {#capture}

maxicom peut garder ce que l'appareil envoie de plusieurs façons :

- des **enregistrements** que vous lancez et arrêtez ;
- une **sauvegarde de session** qui garde tout, faite toute seule, et qui
  revient au lancement suivant ;
- des **replays** des deux ;
- des **captures d'écran** du terminal.

## Qui fait quoi {#what-is-what}

| Type | Fait | Contient | Rejouable |
| --- | --- | --- | --- |
| Sauvegarde de session | Toute seule, à chaque session | Un dossier de fichiers : octets bruts, heures, infos, texte | Oui |
| Enregistrement complet | Par vous | Les mêmes fichiers qu'une session, dans un dossier de votre choix | Oui |
| Enregistrement texte | Par vous | Un fichier `.log` de lignes décodées, à lire | Non |

### Les fichiers d'une session {#the-files-of-a-session}

Une session, ou un enregistrement complet, est un dossier `<name>/` qui
contient :

| Fichier | Contient |
| --- | --- |
| `<name>.raw` | Les octets exactement comme reçus |
| `<name>.times` | L'heure d'arrivée de chaque morceau d'octets |
| `<name>.meta` | Sur quoi ils ont été reçus : l'appareil, les réglages de ligne, l'encodage, la taille du terminal, les profils du lien |
| `<name>.log` | Le texte, à lire |
| `<name>.notices` | Une session seulement : ce que les [notifications](notifications.md#in-the-sessions-folder) ont dit, dès qu'il y en a eu une |
| `<name>.comments` | Une session seulement : les [commentaires](comments.md#kept-with-the-session) sur ses octets, dès qu'il y en a eu un |

Ensemble, le `.raw`, le `.times` et le `.meta` permettent de rejouer et de
restaurer une session comme elle était : les deux modes sont reconstruits à
partir du `.raw`, et le `.comments` remet les commentaires sur leurs octets. Le
`.log` et le `.notices` ne sont jamais relus.

Un enregistrement texte n'est que le `.log` : décodé, découpé en lignes, avec
des heures et des repères ajoutés. C'est pourquoi il ne peut pas être rejoué.

## Enregistrements {#recordings}

### Lancer un enregistrement {#starting-a-recording}

`Ctrl-a l` (ou Record… dans le menu du clic droit) ouvre le dialogue
d'enregistrement. Le flux proposé suit le mode en cours : texte en mode ligne,
complet en mode terminal.

Le nom est rempli pour vous, sans extension. C'est le flux qui l'ajoute,
affichée après le nom : `.log` pour du texte, `/` pour le dossier d'un
enregistrement complet.

![Le dialogue d'enregistrement, pour un enregistrement texte](../images/record-dialog.png)

En plus des [touches des popups](popups.md) :

| Touche | Effet |
| --- | --- |
| Enter | Lance l'enregistrement |
| Tab | Passe de texte à complet |
| Shift-Tab | Inclut tout depuis le début de la session |

Avec la session incluse, l'enregistrement reçoit d'abord tout ce que contient la
sauvegarde de session, puis continue.

### L'arrêter {#stopping}

Pendant un enregistrement, `● REC` s'affiche dans la barre d'état. `Ctrl-a l` à
nouveau, ou un clic sur `● REC`, l'arrête.

Un seul enregistrement tourne à la fois. Un enregistrement complet contient le
texte : vous n'avez donc pas besoin des deux.

Depuis la ligne de commande ou un script, `record-start` et `record-stop` font
la même chose sans le dialogue. Voir
[Enregistrement](command-line.md#recording).

### Enregistrements texte {#text-recordings}

Un enregistrement texte écrit les lignes reçues, décodées, une par ligne. Avec
`timestamp` activé, chaque ligne commence par son heure au format
`timestamp_format`.

En mode ligne, les lignes que vous envoyez sont écrites aussi, après `tx_mark`.

Si l'appareil change pendant l'enregistrement (autre port, baud rate, framing ou
encodage), il continue, avec une ligne qui marque le changement :
`── device: ttyUSB1, 115200 8N1, UTF8 ──`.

### Enregistrements complets {#full-recordings}

Un enregistrement complet écrit un dossier comme celui d'une session : les
octets reçus, leurs heures, le texte, et un `.meta`. Vous pouvez le rejouer avec
`maxicom --replay <folder>`, et grâce au `.meta` le replay décode avec le bon
encodage et montre les réglages de ligne d'origine.

Pendant un replay, un enregistrement complet prend le `.meta` de la session
rejouée. Un fichier rejoué qui n'en a pas donne un enregistrement qui n'en a
pas.

Avec la session incluse, chaque fichier commence par le contenu de la session,
et le `.meta` est celui de la session.

Un enregistrement complet s'arrête, avec une notification, quand l'appareil
change : un autre port, baud rate, framing ou encodage, ou un replay qui
commence ou se termine.

## Sauvegarde de session {#session-backup}

Chaque session est enregistrée, en octets bruts et en texte, sans que vous
fassiez rien. Chacune a son propre dossier :

```text
~/.cache/maxicom/sessions/<date>_<time>_<port>/
```

L'heure est à la milliseconde. Voir
[Installation](install.md#where-its-files-are) pour le dossier sur les autres
systèmes.

La sauvegarde est écrite toutes les 250 ms : un crash ou un `kill` ne perd donc
presque rien.

La sauvegarde et vos enregistrements sont écrits par un thread à part : quand le
disque est lent ou ne répond plus (un lecteur réseau dont le serveur a disparu),
maxicom continue de lire l'appareil et l'écran continue de bouger. Le fichier
d'un enregistrement est quand même ouvert au lancement : un nom impossible à
écrire est donc signalé tout de suite. Si le dossier ou les fichiers de la
sauvegarde ne peuvent pas être créés, une notification dit `Session backup off`
avec la raison.

Ce qui attend d'être écrit reste en mémoire, jusqu'à 32 Mio. Quand le disque n'a
pas répondu pendant 5 secondes, ou que plus que cela attend, un avertissement
dit que le disque ne suit pas ; au-delà de 32 Mio, ce qui arrive n'est pas
sauvegardé, pour qu'un disque bloqué ne remplisse pas la mémoire. Quand le
disque répond à nouveau, une notification dit que les captures s'écrivent à
nouveau, et combien a été perdu s'il y a eu une perte. Les fichiers sautent ce
qui a été perdu, ils ne le mélangent jamais.

Quand vous quittez, maxicom attend jusqu'à 5 secondes que le reste soit écrit.
Si le disque ne répond toujours pas, il quitte quand même et dit dans le shell
que la fin de la sauvegarde ou de l'enregistrement n'est pas écrite.

Elle n'allume pas `● REC`, et ne tourne pas pendant un replay. Votre propre
barre d'état peut la montrer avec la condition `session`, par exemple
`[◆](session?muted:hide)`. La barre par défaut ne le fait pas.

### Son texte {#its-text}

Le `.log` est écrit avec `timestamp`, `timestamp_format`, `record_tx` et
`tx_mark` tels qu'ils étaient au début de la session. Un rechargement les change
pour les enregistrements, jamais pour une sauvegarde en cours.

### Nettoyer les vieilles sessions {#cleaning-up-old-sessions}

Quand une session commence, maxicom supprime :

1. les sessions qui n'ont rien reçu ;
2. puis les plus anciennes, jusqu'à ce que toutes ensemble tiennent dans
   `sessions.max_size` (5 Gio par défaut), et qu'il en reste au plus
   `sessions.keep` s'il est réglé (il vaut `0` par défaut, sans limite : seule
   la taille décide).

Quand de vieilles sessions sont supprimées ainsi, une notification dit combien,
jusqu'à quel jour, et leur taille. La liste des sessions montre à côté de ses
boutons à quel point le dossier est plein.

La session en cours, et celles qui tournent encore dans un autre maxicom,
comptent dans la taille mais ne sont jamais supprimées.

Le nettoyage se fait dans un thread à part : maxicom démarre et enregistre tout
de suite, même avec un gros dossier de sessions sur un lecteur réseau lent, et
la notification arrive une fois le nettoyage fini.

Une session qui dure des jours garde aussi le dossier sous `sessions.max_size`.
Au fur et à mesure qu'elle grandit, les plus anciennes sont supprimées de la
même façon, sans attendre le prochain démarrage. Si la session en cours dépasse
à elle seule `sessions.max_size`, une nouvelle session commence sur le même
lien, et celle qui se termine est supprimée comme les autres. La sortie la plus
récente est toujours gardée, et une notification dit
`Session backup past 5.0GB: a new session started`. La liste des sessions montre
alors plusieurs sessions, chacune avec ses commentaires.

### Récupérer une session à la main {#recovering-a-session-by-hand}

Ouvrez son `.log` pour la lire, ou rejouez-la :

```bash
maxicom --replay ~/.cache/maxicom/sessions/20261028_141500123_ttyUSB0
```

Son `.meta` donne au replay l'encodage, les réglages de ligne et les profils du
lien. Un profil introuvable est sauté avec un avertissement, et le replay tourne
sans lui.

## Restauration {#restore}

Quand vous ouvrez un appareil, sa dernière session peut revenir dans
l'historique. Cela arrive au démarrage et à chaque changement d'appareil (avec
le répertoire, `open`, ou un lien enregistré).

Le mode ligne retrouve les lignes, et le mode terminal l'écran et le scrollback.
Une ligne de séparation suit, avant les données en direct :

```text
── restored: ttyUSB0, 2026-10-28 14:15 → 16:40 ──
```

![Une session restaurée en mode ligne : les anciennes lignes, la séparation, puis celles en direct](../images/restore.png)

Le terminal rejoue la session à la taille qu'elle avait à la fin : les lignes
larges reviennent donc entières. Ensuite, `dimension_mode` l'adapte à la vue.

Les [commentaires](comments.md#restored-and-replayed) de la partie restaurée
reviennent avec elle.

La session est cherchée et lue dans un thread à part : maxicom montre son écran
tout de suite, et ce que l'appareil envoie pendant ce temps attend, pour arriver
après la partie restaurée. Si le disque ne répond pas en 3 secondes (un lecteur
réseau dont le serveur a disparu), la restauration est abandonnée avec
`Session not restored: the disk didn't answer`, et ce qui est arrivé s'affiche.

### L'activer ou la désactiver {#turning-it-on-or-off}

`restore`, dans `[sessions]` :

| Valeur | Effet |
| --- | --- |
| `always` (par défaut) | Restaure |
| `ask` | Demande à chaque fois |
| `never` | Ne restaure pas |

`--restore` (restaurer sans demander) et `--no-restore` décident pour toute
l'exécution, changements d'appareil compris.

Rien n'est restauré pendant un replay.

### Quelle session revient {#which-session-comes-back}

La dernière session du même appareil : même machine (hostname), port, baud rate,
bits de données, parité, bits de stop et encodage. Elle doit aussi :

- avoir reçu quelque chose ;
- ne plus être en cours ;
- s'être terminée il y a moins de `restore_max_age` (`"0s"` veut dire sans
  limite).

Les sessions d'avant la restauration n'ont pas de `.meta` et ne reviennent
jamais.

### La question {#the-question}

Avec `restore = "ask"`, Enter ou `y` restaure, et Esc ou `n` ne restaure pas. Un
clic hors de la question n'y répond pas.

Ce qui arrive entre-temps attend, et s'affiche après la partie restaurée. Si
plus de 4 Mio arrivent, la restauration est abandonnée.

### Ce qui revient {#what-comes-back}

Le dernier 1 Mio du `.raw`, dans les deux modes, découpé en lignes comme le mode
ligne l'avait fait en direct. Chaque ligne et chaque rangée reçoit son heure du
`.times` ; une session qui n'en a pas montre une colonne d'heures vide.

Les lignes que vous avez envoyées en mode ligne n'ont jamais été reçues : elles
ne reviennent donc pas.

Après la partie terminal, tout mode laissé actif par un programme plein écran
(alternate screen, touches curseur, rapports de souris, zone de défilement) est
réinitialisé.

Un `clear` dans la session efface l'écran mais garde ce qui était au-dessus : la
restauration saute l'effacement du scrollback (`ESC [ 3 J`) que le `clear` d'un
shell envoie.

La partie restaurée n'est pas sauvegardée à nouveau, ni comptée dans RX. Le
lancement suivant restaure donc les données de cette session, ou la même
ancienne session si celle-ci n'a rien reçu.

### Changer d'appareil {#switching-devices}

Un changement efface les deux modes et les compteurs RX / TX une fois le nouvel
appareil ouvert, puis restaure comme au démarrage. Quand vous revenez au premier
appareil, sa propre session revient.

Un appareil qui ne s'ouvre pas laisse l'écran comme il était. De nouveaux
réglages de ligne ou un nouvel encodage sur le même port gardent l'historique ;
seule une nouvelle sauvegarde commence.

## Liste des sessions {#session-browser}

`Ctrl-a j` (ou Sessions… dans le menu du clic droit) liste à gauche toutes les
sauvegardes, pour tous les appareils, sous forme d'arbre. Elle s'ouvre sur la
session en cours, avec les groupes au-dessus d'elle ouverts.

Le dossier est lu dans un thread à part : sur un lecteur réseau lent, la liste
s'ouvre tout de suite sur `Reading the folder` et se remplit une fois la lecture
faite, et un rechargement (`r`) garde les lignes affichées pendant ce temps. Le
lien continue d'être lu. Les dernières lignes de la session sélectionnée sont
lues de la même façon : quand cela prend du temps, elles affichent `Reading`
avec une animation. Une suppression se fait là aussi : elle compte les sessions
faites, dit ce qu'elle a supprimé, puis relit le dossier.

Avant qu'un lien soit choisi, le popup « No device » l'ouvre avec `j`, et le
[répertoire](directory.md) avec `J`. Vous pouvez donc lancer maxicom juste pour
lire des sessions passées, sans carte branchée. Voir [Quand il n'y a rien à
choisir](links.md#with-nothing-to-pick).

Le côté droit montre ce qui est sélectionné. Pour une session : son appareil,
son format, ses heures, sa taille et ses dernières lignes. Pour un groupe : le
nombre de sessions, la période couverte, leur taille, et les dernières lignes de
ses sessions les plus récentes, l'une après l'autre.

![La liste des sessions : l'arbre des sessions à gauche, l'appareil, les heures et les dernières lignes de celle sélectionnée à droite](../images/session-browser.png)

### L'arbre {#the-tree}

Les sessions sont groupées par appareil, puis par mois, semaine et jour, les
plus récentes d'abord :

```text
▾ ttyUSB0 115200 8N1 UTF8        43 sessions  38MB
  ▾ 2026-11                      31 sessions  27MB
    ▾ 2026-W45 (Nov 02–08)       12 sessions   9MB
      ▸ Sat 2026-11-07            7 sessions   4MB
        2026-11-06 10:00 → 11:30              1MB
```

Le groupe d'un appareil contient les sessions enregistrées sur la même machine,
la même adresse, avec les mêmes réglages de ligne et le même encodage. Une
session sans `.meta` reste seule en haut.

Les semaines sont des semaines ISO, du lundi au dimanche. Une semaine appartient
au mois de son jeudi, donc elle n'est jamais coupée en deux : une session du
lundi 31 août peut apparaître en septembre si sa semaine est surtout en
septembre.

Un groupe qui ne contient qu'un élément montre directement cet élément. Une
semaine d'un seul jour montre le jour, et un jour d'une seule session montre la
session.

`sessions.group_by` choisit les niveaux de temps, dans n'importe quel ordre.
`["week", "day"]` enlève les mois, et `[]` met les sessions directement sous
leur appareil. Sans niveau semaine, les mois sont ceux du calendrier. Rien ne
bouge sur le disque : l'arbre n'est qu'une façon de montrer le dossier.

### Repères {#marks}

| Repère | Signification |
| --- | --- |
| `●` | En cours ; elle ne peut pas être supprimée |
| `○` | Restaurée dans l'historique à l'ouverture de l'appareil |
| `?` | Pas de `.meta` : d'avant la restauration |

Un groupe montre le repère de ce qu'il contient : même fermé, il vous dit donc
où est la session en cours.

### Touches {#keys}

En plus des [touches des popups](popups.md) :

| Touche | Effet |
| --- | --- |
| Enter | Ouvre ou ferme le groupe sélectionné ; rejoue la session sélectionnée |
| Right | Ouvre le groupe sélectionné |
| Left | Ferme le groupe sélectionné, ou remonte au groupe au-dessus |
| `p` | Rejoue la session ou le groupe sélectionné, voir [Rejouer un groupe](#replaying-a-group) |
| `d`, `Del` | Supprime la session sélectionnée, ou les sessions d'un groupe sauf celles en cours, après une question |
| `D` | Supprime tout sauf celles en cours, après une question |
| `s` | Passe de l'arbre à une liste de toutes les sessions, les plus récentes d'abord |
| `n` | [Nomme](#naming-a-session) la session sélectionnée |
| `/` | [Cherche](#searching-the-sessions) dans la session ou le groupe sélectionné, les plus anciennes d'abord |
| `?` | Y cherche, les plus récentes d'abord |

### Nommer une session {#naming-a-session}

Une session a une date et un port, ce qui est peu pour distinguer une journée de
tests sur une carte. `n` donne un nom à la session sélectionnée, gardé dans son
`.meta`. Enter l'enregistre, Esc la laisse comme elle était, et un nom vide
l'enlève.

Le nom s'affiche dans l'arbre et la liste, dans les détails de la session, et
dans les séparations d'une [restauration](#restore) et d'un [replay de
groupe](#replaying-a-group) :

```text
── restored: boot test, ttyUSB0, 2026-11-07 10:15 → 16:15 ──
```

Pour la session en cours, `n` marche aussi, tout comme
[`session-name`](command-line.md#naming-the-session) sur la ligne de commande.
Une nouvelle session commence sans nom, même sur le même appareil.

Seule une session a un nom : un groupe est une vue du dossier, pas quelque chose
sur le disque. Une session sans `.meta` ne peut pas en avoir, et une session en
cours dans un autre maxicom se nomme depuis ce maxicom, qui tient son `.meta` à
jour.

### Chercher dans les sessions {#searching-the-sessions}

« Quand le brownout est-il apparu pour la première fois ? » est une question
pour toutes les sessions à la fois. `/` cherche dans les sessions de la ligne
sélectionnée : une session, un jour, une semaine, un mois ou un appareil. `?`
fait la même chose, la session la plus récente d'abord, chacune à partir de sa
fin. Dans le champ, Tab passe à toutes les sessions du dossier, et revient. Sur
une session en cours, celle où la liste s'ouvre, le champ commence sur toutes
les sessions, car ses résultats ne pourraient pas être rejoués. Le bouton
Search, sous la ligne du dossier, ouvre aussi le champ.

La recherche lit le `.raw` de chaque session, tel que reçu, et trouve les lignes
qui contiennent votre texte, sans tenir compte de la casse. Les séquences
d'échappement sont retirées d'abord : un mot affiché en deux couleurs est donc
trouvé. Seul ce que l'appareil a envoyé est fouillé, pas ce que vous avez tapé.

Une animation tourne pendant la lecture. Esc l'arrête et revient aux sessions. À
la fin, les résultats prennent la place des sessions :

```text
15 hits for 'brownout' in every session (399 sessions), oldest first

2026-11-19 23:58:38  ttyUSB0  E (1532) power: Brownout detector was triggered
2026-11-20 16:25:22  ttyUSB0  E (2210) power: Brownout detector was triggered
```

Chaque résultat montre l'heure d'arrivée de la ligne, le nom de la session (ou
son appareil si elle n'en a pas) et la ligne, avec le texte trouvé en
surbrillance. Les 500 premiers résultats sont listés. Enter [rejoue la session
jusqu'au résultat](#replaying-up-to-a-search-hit), et Esc revient aux sessions.

La même recherche existe sur la ligne de commande et pour un programme, avec des
filtres par appareil et par date : voir [Chercher dans les
sessions](command-line.md#searching-the-sessions).

## Replay {#replay}

Un replay rejoue un enregistrement comme si un appareil l'envoyait. Il accepte :

- le dossier d'un enregistrement, son `.raw` ou son `.meta` ;
- n'importe quel fichier `.raw`, même capturé par un autre outil, rejoué sans
  ses informations.

Un `.log` est refusé : son texte n'est pas ce qui a été reçu. Les
[commentaires](comments.md#restored-and-replayed) d'une session s'affichent
quand leurs octets sont joués.

Le fichier est lu à l'avance par un thread à part : sur un disque lent, le
replay peut attendre, mais jamais l'écran ni les touches.

### En lancer un {#starting-one}

| Depuis | Écrivez |
| --- | --- |
| Le shell | `maxicom --replay <path>` |
| La ligne de commande | `replay <path>` ou `open file://<path>` |

Par défaut, il joue aussi vite que possible, un buffer après l'autre.
`--delay <ms>`, ou `replay <path> <ms>`, attend ce temps entre deux buffers,
pour regarder un boot défiler.

### Le contrôler {#controlling-it}

| Commande | Effet |
| --- | --- |
| `replay-pause` / `replay-resume` | Met en pause / reprend |
| `replay-speed <ms>` | Change le délai |
| `replay-restart` | Le rejoue depuis le début, sur un écran vide |
| `replay-stop` | Revient au lien en direct |

Lancez-les depuis la [ligne de commande](command-line.md), ou mettez-les sur des
touches.

Pendant qu'il joue, la barre d'état affiche `▷ RUN 42%` (puis `PAUSE` ou `END`),
avec `{replay_state}` et `{replay_percent}`.

### Rejouer un groupe {#replaying-a-group}

`p` sur un groupe de la [liste des sessions](#session-browser) charge toutes ses
sessions, les plus anciennes d'abord : vous pouvez ainsi parcourir et fouiller
un jour ou une semaine d'un seul coup. Il n'est pas joué à un certain rythme :
il s'ouvre déjà chargé, à sa fin. Les commandes ci-dessus ne s'y appliquent donc
pas, sauf `replay-stop`. Un groupe qui contient la session en cours s'arrête
juste avant elle.

#### Pendant le chargement {#while-it-loads}

Un gros groupe prend un moment à charger. Un popup montre où il en est : quel
mode se remplit et avec quelle session, une jauge, les octets lus, la vitesse et
le temps restant. La partie du mode ligne se charge d'abord, puis celle du mode
terminal. Avant cela, le popup affiche `Counting the lines to load` pendant que
maxicom cherche quelle part du groupe les deux modes peuvent contenir.

Les sessions sont lues dans un thread à part : l'écran continue donc de bouger
et Esc marche à tout moment, même si le dossier des sessions est sur un lecteur
réseau lent.

```text
┌ Loading 12 sessions ─────────────────────────┐
│       ⠹ Terminal mode, session 3 of 12       │
│                                              │
│    [███████████░░░░░░░░░░░░░░░░░░░]  37%     │
│          120M/322M  48M/s  ETA 0:01          │
│                                              │
│                   Esc Stop                   │
└──────────────────────────────────────────────┘
```

Esc arrête le chargement et revient au lien en direct, comme `replay-stop`. Rien
du groupe n'est gardé : ce qui était déjà chargé est la partie la plus ancienne.

Une ligne après chaque session marque sa fin :

```text
── end of session: ttyUSB0, 2026-11-07 09:00 → 11:30 ──
```

Le groupe s'ouvre en mode terminal, sur ses dernières lignes. Le mode terminal
ne garde que ses `history_size` rangées, et au plus `rx_bytes` du groupe (48 Mio
par défaut) : il est rempli avec les octets reçus déjà gardés, donc chaque
session n'est lue qu'une fois. Pour une semaine entière, passez en mode ligne
avec `Ctrl-a m`. Pour le replay, le mode ligne a un historique à lui de 1 000
000 de lignes, ou `line_mode.history_size` si c'est plus. Les programmes plein
écran ne se dessinent pas en mode ligne : lisez ces parties en mode terminal.

Une notification dit si quelque chose ne tient pas :

| Notification | Signification |
| --- | --- |
| `Loaded 12 sessions` | Tout est dans les deux modes |
| `Loaded 12 sessions. Terminal mode keeps the last 100000 rows, line mode has them all` | Le mode ligne a tout, le mode terminal la fin |
| `Loaded the last 9 of 31 sessions: line mode holds 1000000 lines` | Les sessions les plus anciennes ne sont pas chargées |
| `Loaded 3 sessions without the start of the oldest: line mode holds 1000000 lines` | La session la plus ancienne est coupée |

Seul ce que les deux modes peuvent contenir est lu, compté en lignes à partir de
la session la plus récente : un groupe énorme ne prend donc pas plus de temps à
ouvrir qu'un moyen. Un groupe de 105 Mo de lignes courtes s'est ouvert en une
demi-seconde environ. Revenir au lien en direct libère les historiques du replay
pour que maxicom s'en resserve, mais le système ne récupère peut-être pas toute
cette mémoire avant que maxicom quitte.

#### Un clear dans une session {#a-clear-in-a-session}

Un `clear` dans une des sessions efface l'écran, mais pas l'historique
au-dessus : les sessions précédentes restent en mode terminal, comme en mode
ligne. Le `clear` d'un shell efface aussi le scrollback du terminal
(`ESC [ 3 J`), et un replay de groupe saute cette partie. Une
[restauration](#restore) fait pareil. En direct, et dans le replay d'une seule
session, `clear` efface le scrollback comme d'habitude.

### Rejouer jusqu'à un résultat de recherche {#replaying-up-to-a-search-hit}

Enter sur un résultat de [recherche](#searching-the-sessions) charge cette
session seule, de son début à la fin de la ligne trouvée, et rien après. La
ligne trouvée est la dernière, avec une séparation en dessous :

```text
E (1532) power: Brownout detector was triggered
── search hit above, the rest not loaded: ttyUSB0, 2026-11-19 23:57 → 23:59 ──
```

Comme un groupe, elle s'ouvre déjà chargée, en mode terminal. Quelle que soit la
longueur de la session, la ligne trouvée est toujours gardée, car c'est la
dernière chose chargée. Elle clignote un instant, comme la ligne d'une marque
après un saut (`flash`, dans [`[ui.marks]`](settings.md#uimarks), désactive les
deux). Remontez pour voir ce qui précède.

Depuis la ligne de commande, `replay-at <session> <offset>` fait la même chose
avec la `session` et l'`offset` d'un résultat, tels que la réponse d'une
recherche les donne.

### Revenir au lien en direct {#back-to-the-live-link}

Un replay lancé depuis l'application prend la place du lien en direct, mais le
lien reste ouvert derrière. Pour y revenir, utilisez `Ctrl-a L`, un clic sur
`« live` dans la barre d'état, ou Back to live dans le menu du clic droit.

Rien n'est envoyé à un replay : les commandes qui envoient sont refusées, et les
triggers ne se déclenchent pas.

## Captures d'écran {#screenshots}

Les captures d'écran enregistrent l'écran du terminal, en mode terminal
seulement. En mode ligne, les touches se contentent de le dire.

| Touche | Le dialogue s'ouvre sur |
| --- | --- |
| `Ctrl-a k` (ou Screenshot dans le menu du clic droit) | `ansi` : `.ans`, avec les couleurs |
| `Ctrl-a K` | `text` : `.txt`, les caractères seulement |

L'écran est pris tout de suite, dans les deux formats. Un dialogue demande
ensuite où l'enregistrer : Enter l'enregistre au chemin affiché, Esc
l'abandonne, et Tab change de format.

La commande `screenshot <name>` enregistre sans le dialogue, voir [Ligne de
commande](command-line.md#search-selection-and-screenshots).

## Chemins et noms {#paths-and-names}

Ces règles valent pour les enregistrements et les captures d'écran :

- un `~` au début est votre dossier personnel ;
- les dossiers absents sont créés ;
- un `dir` vide est le dossier en cours ;
- les noms sont des modèles strftime, remplis à l'ouverture du dialogue.

## Réglages {#settings}

Tous dans `config.toml`, donnés ici avec leurs valeurs par défaut :

- `[capture]` règle les enregistrements ; ses réglages de texte valent aussi
  pour la sauvegarde de session.
- `[sessions]` règle la sauvegarde de session et la restauration.
- `[screenshot]` règle les captures d'écran.

```toml
[capture]
dir = ""                                 # dossier des enregistrements
name = "maxicom_%Y%m%d_%H%M%S"           # sans extension : .log, ou un dossier
timestamp = true                         # l'heure sur chaque ligne de texte
record_tx = true                         # les lignes envoyées dans les fichiers texte (mode ligne)
tx_mark = "> "                           # avant chaque ligne envoyée, "" pour rien

[sessions]
enabled = true                           # sauvegarde de session (lu au démarrage)
keep = 0                                 # sessions gardées, 0 : sans limite (la taille seule)
max_size = "5G"                          # toutes les sessions, K/M/G/T, "0" : sans limite
group_by = ["month", "week", "day"]      # l'arbre de la liste des sessions, dans n'importe quel ordre
restore = "always"                       # always, ask ou never
restore_max_age = "1d"                   # depuis sa fin, "0s" : sans limite

[screenshot]
dir = ""
name = "screen_%Y%m%d_%H%M%S"            # le format ajoute .txt ou .ans
```
