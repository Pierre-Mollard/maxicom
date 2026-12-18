# Protocole de l'API {#api-protocol}

Cette page est la spécification complète du protocole derrière l'[API](api.md)
de maxicom : comment un programme se connecte, les messages qu'il envoie et
reçoit, toutes les méthodes, toutes les notifications et toutes les erreurs.
Elle est écrite pour quelqu'un qui construit un client. Pour utiliser l'API
depuis le shell ou Python, commencez par [API](api.md) et
[Scripts](scripting.md), qui cachent tout cela.

## En un coup d'œil {#at-a-glance}

| Partie | Ce que c'est |
| --- | --- |
| Transport | Un socket local : un fichier de socket Unix, un named pipe sous Windows. `maxicom api` donne les mêmes octets sur ses stdin et stdout |
| Encodage | JSON en UTF-8 |
| Découpage | Un message par ligne, terminé par un saut de ligne (`\n`) |
| Protocole | [JSON-RPC 2.0](https://www.jsonrpc.org/specification), sans batch, avec les `params` donnés par leur nom |
| Version | 1, donnée par `hello` dans `api` |
| Sens | Le programme envoie des requêtes ; maxicom répond, et envoie des notifications aux programmes abonnés |

Une session ressemble à ceci, `→` pour ce que le programme envoie et `←` pour ce
que maxicom envoie :

```text
→ {"jsonrpc":"2.0","id":1,"method":"hello","params":{"client":"bench"}}
← {"jsonrpc":"2.0","id":1,"result":{"api":1,"version":"0.1.5","pid":4242,"link":"tcp://192.168.1.40:4000","name":null,"address":"tcp://192.168.1.40:4000","since":"2026-11-28T22:50:01.416Z","access":{"read":"on","control":"on","device":"on"}}}
→ {"jsonrpc":"2.0","id":2,"method":"subscribe","params":{"events":["rx"]}}
← {"jsonrpc":"2.0","id":2,"result":{"last":1,"oldest":1,"rx":13,"tx":0,"history":1,"rows":0,"events":["rx"]}}
→ {"jsonrpc":"2.0","id":3,"method":"run","params":{"command":"send \"version\\r\"; wait-for-ms 2000 v1."}}
← {"jsonrpc":"2.0","id":3,"result":{"job":0,"notes":["Waiting for 'v1.'","wait-for: 'v1.' came in"],"values":[{"query":"wait-for","command":"wait-for-ms 2000 \"v1.\"","value":"v1."}]}}
← {"jsonrpc":"2.0","method":"rx","params":{"newest":32}}
→ {"jsonrpc":"2.0","id":4,"method":"query","params":{"command":"raw-since 13"}}
← {"jsonrpc":"2.0","id":4,"result":{"oldest":0,"newest":32,"cut":false,"start":13,"bytes":"dmVyc2lvbg0KdjEuNC4yDQo+IA=="}}
```

Le programme dit qui il est, commence à suivre les octets reçus à partir de la
position 13, envoie `version` et attend la réponse, puis lit les 19 octets
arrivés : `version\r\nv1.4.2\r\n> `.

## Transport {#transport}

### Le socket {#the-socket}

Chaque maxicom avec `[api] enabled = true` écoute sur son propre socket, nommé
d'après son identifiant de processus. Sous Linux et macOS, c'est le fichier de
socket `maxicom-<pid>.sock` dans le dossier des sockets de maxicom ; sous
Windows, le named pipe `\\.\pipe\maxicom-<pid>`. [Où elle
écoute](api.md#where-it-listens) donne le dossier sur chaque système.

Seul l'utilisateur qui lance maxicom peut se connecter : le dossier des sockets
n'est qu'à lui, et le pipe n'accepte que son compte. Il n'y a pas d'autre
authentification, et pas de port réseau.

Pour trouver les maxicom en cours, listez le dossier des sockets et
connectez-vous à chaque `maxicom-<pid>.sock` : un fichier qui refuse la
connexion est celui d'un maxicom mort, et le prochain maxicom le supprimera.
Sous Windows, listez les pipes dont le nom commence par `maxicom-`.

### À travers `maxicom api` {#through-maxicom-api}

`maxicom api` se connecte à un maxicom et copie les octets dans les deux sens,
entre le socket et ses propres stdin et stdout. Un programme qui le lance,
souvent à travers SSH (`ssh bench maxicom api`), parle le même protocole sur ses
pipes que sur le socket, octet pour octet. Voir [Les programmes par
SSH](api.md#programs-over-ssh-maxicom-api) pour ses options et ses codes de
sortie.

### Connexions {#connections}

Chaque connexion est une session à part. Ce qu'une session contient vit aussi
longtemps que sa connexion :

| Une session contient | Réglé par |
| --- | --- |
| Le nom du programme | `hello` avec `client` |
| Ce qu'elle suit | `subscribe` et `unsubscribe` |
| Ses travaux, en cours ou en attente | `run` et `send` |
| Ce que vous lui avez autorisé jusqu'à sa déconnexion | Votre « toujours » dans le popup de question |

Quand la connexion se ferme, d'un côté ou de l'autre, ses travaux sont annulés
et le reste est oublié, sauf le `busy` et le `narrate` d'un
[appelant](#drop). Un programme qui se reconnecte commence une nouvelle
session ; il peut récupérer les événements manqués avec `subscribe` et `since`.

maxicom ferme une connexion quand une ligne n'est pas du JSON ou est trop longue
(voir [Découpage](#framing)), quand vous lancez `disconnect-clients`, et quand
il quitte. Le programme voit alors la fin de son entrée.

Deux limites empêchent un programme de faire grossir la mémoire de maxicom :

- **Un programme qui arrête de lire.** maxicom garde ce qu'il doit écrire à un
  programme tant que celui-ci ne le lit pas, jusqu'à 64 Mio. Au-delà, il ferme
  la connexion et le dit dans une notification. Un programme qui lit, même
  lentement, n'en approche jamais.
- **64 connexions à la fois.** Une de plus est fermée dès son arrivée. Un
  programme qui se connecte pour chaque requête, comme `maxicom cli`, n'en
  approche jamais non plus.

`hello` n'est pas obligatoire : un programme peut commencer par n'importe quelle
requête. C'est quand même le bon endroit pour commencer, pour vérifier la
version et apprendre ce que les niveaux autorisent.

## Découpage {#framing}

Chaque message est une ligne : une valeur JSON, puis un saut de ligne. Le
programme l'écrit d'un coup ou par morceaux, maxicom lit jusqu'au saut de ligne.

| Sur une ligne | maxicom |
| --- | --- |
| `\r\n` à la fin, ou des espaces autour du JSON | Les retire |
| Rien, ou seulement des espaces | Saute la ligne |
| Des octets qui ne sont pas de l'UTF-8, ou un texte qui n'est pas du JSON | Répond avec une erreur -32700 et ferme la connexion : le flux est désynchronisé |
| Plus de 1 Mio sans saut de ligne | Répond avec une erreur -32700 et ferme la connexion |

maxicom écrit chacun de ses messages sur une ligne, sans espace entre les
éléments JSON et avec un seul `\n` à la fin. Un texte n'y contient jamais de
vrai saut de ligne : JSON l'écrit `\n`.

## Messages {#messages}

### Requêtes {#requests}

Une requête est un objet JSON :

| Membre | Type | Contenu |
| --- | --- | --- |
| `jsonrpc` | string | Toujours `"2.0"` |
| `method` | string | Le nom de la méthode, voir [Méthodes](#methods) |
| `params` | object | Les paramètres de la méthode, par leur nom. Absent si elle n'en prend pas |
| `id` | string, number ou `null` | Une valeur de votre choix : la réponse la reprend. Absent pour une notification |

Les membres que maxicom ne connaît pas sont ignorés, au premier niveau et dans
`params`.

### Réponses {#replies}

Chaque requête avec un `id` reçoit exactement une réponse, avec le même `id` et
soit un `result`, soit un `error` :

```json
{"jsonrpc":"2.0","id":7,"result":{"events":["link-lost"]}}
{"jsonrpc":"2.0","id":8,"error":{"code":-32601,"message":"no method 'stats'"}}
```

Une erreur est un objet avec un `code`, un nombre (voir [Erreurs](#errors)), et
un `message`, un texte fait pour des humains. Un `run` dont la ligne s'est
arrêtée en route a aussi `data` quand les commandes d'avant ont donné quelque
chose : son `job`, ses `notes` et ses `values`, comme son résultat l'aurait
fait. Aucune autre erreur n'a de `data`.

Une erreur sur la ligne elle-même, quand maxicom ne peut pas dire de quelle
requête il s'agit, a `"id": null`. Une requête dont l'`id` est `null` reçoit
aussi une réponse avec `"id": null` : donnez donc à chaque requête son propre id
pour distinguer les réponses.

### Notifications du programme {#notifications-from-the-program}

Une requête sans `id` est une notification : elle ne reçoit pas de réponse, pas
même une erreur. Certaines méthodes font quand même leur travail :

| Méthode envoyée comme notification | maxicom |
| --- | --- |
| `hello` | Garde le nom `client`, ne répond rien |
| `query`, `subscribe` | Ne fait rien : elles n'existent que pour leur réponse |
| `run`, `send` | Lance le travail ; rien ne dit quand il se termine |
| `cancel`, `unsubscribe` | Le fait |

### Notifications de maxicom {#notifications-from-maxicom}

maxicom envoie des notifications aux sessions abonnées : les événements, et
l'annonce qu'un flux a avancé. Un `run` ou un `send` avec `announce` en reçoit
une de plus, le numéro de son travail. Elles ont une `method` et des `params`,
et pas d'`id` :

```json
{"jsonrpc":"2.0","method":"rx","params":{"newest":1199}}
```

Voir [Notifications](#notifications) pour chacune.

### Ordre {#order}

- Associez chaque réponse à sa requête par l'`id`. Les réponses n'arrivent pas
  toujours dans l'ordre des requêtes : un `run` ou un `send` répond quand son
  travail se termine, ce qui peut être bien plus tard, et une erreur sur une
  ligne elle-même (pas du JSON, pas une requête) peut arriver avant les réponses
  aux lignes envoyées avant elle.
- Les autres requêtes d'une connexion reçoivent leur réponse dans l'ordre où
  elles sont arrivées.
- maxicom traite les requêtes à chaque tour de sa boucle, environ toutes les 10
  ms. Dans un tour, il répond d'abord, puis envoie les réponses des travaux
  terminés, puis les événements, puis les notifications des flux.
- La réponse à `subscribe` arrive avant les événements qu'elle renvoie pour
  `since`.
- Les événements arrivent dans l'ordre de leur `seq`, et chacun une seule fois.

### Différences avec JSON-RPC 2.0 {#differences-from-json-rpc-20}

| JSON-RPC 2.0 | maxicom |
| --- | --- |
| Les batches : un tableau de requêtes | Refusés avec -32600 : une requête par ligne |
| `params` par position (un tableau) | Refusé avec -32602 |
| Le `data` d'une erreur | Seulement celui d'un `run` arrêté, ce qui a tourné avant |
| Une notification ne reçoit pas de réponse | Pareil, même quand elle échoue |
| Le transport est laissé libre | JSON séparé par des sauts de ligne sur un socket local |

## Méthodes {#methods}

| Méthode | Effet | Niveau |
| --- | --- | --- |
| [`hello`](#hello) | Dit qui est ce maxicom et ce que le programme peut faire | Aucun : répond toujours |
| [`query`](#query) | Lance un getter et donne sa valeur tout de suite | `read` |
| [`run`](#run) | Lance une ligne de commande comme un travail, répond quand il se termine | Celui de chaque commande |
| [`send`](#send) | Envoie des octets bruts à l'appareil | `device` |
| [`cancel`](#cancel) | Arrête les travaux de cette session | Aucun |
| [`drop`](#drop) | Termine le `busy` et le `narrate` du programme | Aucun |
| [`subscribe`](#subscribe) | Demande des événements et des flux | `read` |
| [`unsubscribe`](#unsubscribe) | En arrête certains, ou tous | `read` |

Les niveaux sont ceux que vous réglez dans `[api]`, voir
[Permissions](api.md#permissions). Une méthode qu'ils refusent reçoit
l'erreur 111.
Tout autre nom de méthode reçoit -32601.

### hello {#hello}

Dit qui est ce maxicom, et donne ses niveaux au programme.

| Paramètre | Type | Obligatoire | Contenu |
| --- | --- | --- | --- |
| `client` | string | non | Le nom du programme : le popup de question et les événements qu'il cause le montrent. Un `hello` suivant le remplace |
| `caller` | string | non | Qui fait les appels, pour un programme qui se connecte à chacun, comme `maxicom cli` : les connexions de mêmes `client` et `caller` vous sont montrées comme une seule |

| Résultat | Type | Contenu |
| --- | --- | --- |
| `api` | number | La version du protocole, 1 |
| `version` | string | La version de maxicom, comme `"0.1.5"` |
| `pid` | number | Son identifiant de processus |
| `link` | string | Le lien qu'il utilise, comme la barre d'état le nomme |
| `name` | string ou `null` | Le nom du lien enregistré, `null` quand le lien n'est pas enregistré |
| `address` | string | L'adresse du lien : un périphérique, `tcp://host:port`... |
| `since` | string | Quand ce maxicom a démarré, une [date](#times) |
| `access` | object | `read` (`"on"` ou `"off"`), `control` et `device` (`"on"`, `"ask"` ou `"off"`) |

Erreurs : -32602 quand `client` ou `caller` n'est pas un texte.

### query {#query}

Lance un getter et donne sa valeur. Une requête s'exécute tout de suite, hors de
la file des travaux : elle n'attend jamais et ne change rien.

| Paramètre | Type | Obligatoire | Contenu |
| --- | --- | --- | --- |
| `command` | string | oui | Un getter avec ses arguments, écrit comme sur la ligne de commande : `"raw-since 1180 4096"` |

Le résultat est la valeur du getter en JSON, voir [Valeurs](#values). Les
getters et ce que chacun donne sont listés dans [Lire
l'état](command-line.md#reading-the-state). Les commandes qui ouvrent pour vous
un popup de contenu, `marks`, `triggers`, `notifications` et `clients`, donnent
ce contenu comme valeur.

```json
{"jsonrpc":"2.0","id":2,"method":"query","params":{"command":"get local-echo"}}
{"jsonrpc":"2.0","id":2,"result":false}
```

Erreurs : -32602 quand `command` est absent ou n'est pas un texte ; 101 à 106
quand la ligne est illisible ; 107 quand le getter ne peut pas répondre (par
exemple un getter du mode ligne quand ce mode n'est pas alimenté) ; 108 pour une
commande de `[commands]` avec des arguments ; 110 quand la ligne n'est pas un
seul getter, comme `"status; get local-echo"` ou `"set local-echo on"` ; 111
quand `read` est à off.

### run {#run}

Lance une ligne de commande comme un travail de cette session, de la même façon
que la ligne de commande lance ce que vous tapez, et répond quand le travail se
termine.

| Paramètre | Type | Obligatoire | Contenu |
| --- | --- | --- | --- |
| `command` | string | oui | Une ligne de commande : une commande ou plusieurs séparées par `;` |
| `announce` | boolean | non | `true` : une notification [`job`](#job) donne le numéro du travail dès qu'il est dans la file. `false` par défaut |

La ligne est d'abord analysée. Si elle est illisible, la réponse est une erreur
immédiate et rien ne tourne. Sinon, le travail entre dans la file, qui lance les
travaux l'un après l'autre, le plus ancien d'abord, y compris les vôtres et ceux
des triggers. Plusieurs `run` peuvent être en cours sur une connexion, chacun
avec son propre `id`. Chaque commande est soumise au niveau de son type quand
vient son tour : elle s'exécute, elle est refusée, ou le popup de question vous
la montre.

| Résultat | Type | Contenu |
| --- | --- | --- |
| `job` | number ou `null` | Le numéro du travail, pour `cancel`. `null` quand il n'y avait rien à lancer |
| `notes` | tableau de string | Ce que les commandes ont dit, comme elles le feraient dans une notification |
| `values` | tableau d'object | La valeur de chaque getter de la ligne, dans l'ordre |

Chaque entrée de `values` a `query`, le nom du getter (`"get"`), `command`, le
getter tel qu'il a tourné (`"get local-echo"`), et `value`, sa valeur. Un
`wait-for` en fait partie : sa valeur est le texte arrivé. Un `search-sessions`
aussi, avec ses résultats ([Chercher dans les
sessions](command-line.md#searching-the-sessions)). Un `select` aussi : sa
valeur est la [sélection](#the-selection) qu'il a faite, et son `command` est le
`select` des extrémités qu'il a prises, les colonnes au-delà de la fin étant
ramenées.

```json
{"jsonrpc":"2.0","id":3,"method":"run","params":{"command":"set local-echo on; get local-echo"}}
{"jsonrpc":"2.0","id":3,"result":{"job":1,"notes":[],"values":[{"query":"get","command":"get local-echo","value":true}]}}
```

Une ligne qui n'a rien à lancer, comme `" ; "`, répond tout de suite avec
`"job": null`. Une ligne qui commence par `cancel` annule d'abord les travaux de
cette session, puis lance le reste ; quand il ne reste rien, la réponse donne
les messages de `cancel` avec `"job": null`.

Quand le travail s'arrête avant sa fin, la réponse est une erreur. Son message
nomme la commande et dit pourquoi, et combien de commandes restaient :
`"send: device access is off in [api] (1 more not run)"`. Une commande qui vient
d'une commande nommée (de `[commands]`) commence par ce nom :
`"board-reset: dtr: a TCP link has no control lines, its bridge sets them (2
more not run)"`.

Quand les commandes d'avant ont donné des messages ou des valeurs, le `data` de
l'erreur les contient, comme le résultat l'aurait fait :
`{"job": 4, "notes": [...], "values": [...]}`.

| Code | Le travail s'est arrêté parce que |
| --- | --- |
| 107 | Une commande a échoué : le lien ne pouvait pas la faire, un fichier n'existait pas, un `wait-for` a dépassé son temps |
| 111 | Une commande a été refusée par les niveaux, ou a besoin de vous au clavier (`settings`, `mark` sans lettre) |
| 112 | Vous avez refusé une commande dans le popup de question, ou n'avez pas répondu avant `ask_timeout` |
| 113 | Il a été annulé : par le `cancel` de cette session, par le vôtre, par `disconnect-clients` |

Erreurs immédiates : -32602 quand `command` est absent ou n'est pas un texte, ou
quand `announce` n'est pas un booléen ; 101 à 106 et 108 quand la ligne est
illisible.

Le numéro du travail arrive avec la réponse, une fois le travail terminé. Pour
annuler un travail pendant que d'autres de la session tournent, demandez son
numéro tout de suite avec `announce`, puis envoyez `cancel` avec lui :

```json
{"jsonrpc":"2.0","id":7,"method":"run","params":{"command":"wait-for-ms 60000 OK","announce":true}}
{"jsonrpc":"2.0","method":"job","params":{"id":7,"job":4}}
{"jsonrpc":"2.0","id":8,"method":"cancel","params":{"job":4}}
{"jsonrpc":"2.0","id":8,"result":{"notes":["Cancelled job 4"]}}
{"jsonrpc":"2.0","id":7,"error":{"code":113,"message":"cancelled"}}
```

Le travail d'un programme ne montre jamais de notification et n'ouvre jamais de
popup, sauf `notify`, qui est fait pour cela.

### send {#send}

Envoie des octets bruts à l'appareil, donnés en base64. C'est le même travail
qu'un `run` d'une seule commande `send` : soumis au niveau `device`, mis dans la
file avec les autres, avec une réponse une fois les octets écrits.

| Paramètre | Type | Obligatoire | Contenu |
| --- | --- | --- | --- |
| `bytes` | string | oui | Les octets, en base64 avec remplissage (RFC 4648) |
| `announce` | boolean | non | Comme pour `run` |

Le résultat est celui de `run` : `{"job": 3, "notes": [], "values": []}`. Ses
erreurs sont aussi celles de `run`, et -32602 quand `bytes` est absent ou n'est
pas du base64.

### cancel {#cancel}

Arrête les travaux de cette session : celui en cours et ceux en attente, ou un
seul.

| Paramètre | Type | Obligatoire | Contenu |
| --- | --- | --- | --- |
| `job` | number | non | Le travail à arrêter. Absent : tous ceux de cette session |

| Résultat | Type | Contenu |
| --- | --- | --- |
| `notes` | tableau de string | Ce qui a été arrêté, comme `cancel` le dit : `"Cancelled job 3"` |

Chaque `run` ou `send` qui attend un travail annulé reçoit sa réponse,
l'erreur 113.
Un programme ne peut annuler que ses propres travaux.

Erreurs : -32602 quand `job` n'est pas un nombre, ou n'est pas un travail de
cette session encore en cours ou en attente.

### drop {#drop}

Termine tout de suite le `busy` et le `narrate` du programme. Ils survivent à la
connexion d'un programme qui a donné un `caller` dans son [`hello`](#hello),
jusqu'à ce que sa prochaine connexion avec les mêmes `client` et `caller` les
change, ou jusqu'à ce qu'il ne fasse aucun appel pendant `client_idle`. `drop` y
met fin, et le prochain appel de cet appelant est annoncé de nouveau. Aucun
paramètre.

| Résultat | Type | Contenu |
| --- | --- | --- |
| `notes` | tableau de string | `"Dropped 'flash'"`, ou `"Nothing to drop"` |

### subscribe {#subscribe}

Ajoute des types d'événements et des flux à ce que suit cette session.

| Paramètre | Type | Obligatoire | Contenu |
| --- | --- | --- | --- |
| `events` | tableau de string | non | Des [types d'événements](#events) et des [flux](#streams). Absent : tous les types et tous les flux |
| `since` | number | non | Le `seq` d'un événement : les événements gardés après lui sont renvoyés, pour les types que cet appel ajoute |

Chaque appel s'ajoute à ce que la session suit déjà ; `[]` n'ajoute rien et
donne seulement où en sont les choses.

| Résultat | Type | Contenu |
| --- | --- | --- |
| `last` | number | Le `seq` du dernier événement jusqu'ici, 0 s'il n'y en a pas |
| `oldest` | number | Le `seq` du plus ancien événement gardé. Au-delà de `last` quand aucun n'est gardé |
| `rx` | number | La position que recevra le prochain octet reçu |
| `tx` | number | Le nombre d'octets envoyés sur ce lien, voir [Pages](#pages) pour savoir quand il repart de zéro |
| `history` | number | Le numéro que recevra la prochaine ligne du mode ligne |
| `rows` | number | Le numéro que recevra la prochaine rangée du terminal à monter dans le scrollback |
| `events` | tableau de string | Tout ce que cette session suit maintenant : les types, puis les flux |

maxicom garde les 1000 derniers événements. Avec `since`, la réponse arrive
d'abord, puis une notification `event` pour chaque événement gardé après `since`
parmi les types qui viennent d'être ajoutés, du plus ancien au plus récent. Les
types déjà suivis par la session ne sont pas renvoyés : elle les a reçus quand
ils ont eu lieu. Un événement plus ancien que `oldest` a disparu ; comparez
`since` à `oldest` pour savoir s'il en manque.

Les champs des flux disent où commencer à lire : `raw-since` à partir de `rx`,
`history-since` à partir de `history`, `rows-since` à partir de `rows`.

Erreurs : -32602 quand `events` n'est pas un tableau de textes, nomme quelque
chose qui n'est ni un type ni un flux, ou quand `since` n'est pas un nombre ;
111 quand `read` est à off.

### unsubscribe {#unsubscribe}

Retire des types d'événements et des flux de ce que suit cette session.

| Paramètre | Type | Obligatoire | Contenu |
| --- | --- | --- | --- |
| `events` | tableau de string | non | Ce qu'il faut arrêter de suivre. Absent : tout |

| Résultat | Type | Contenu |
| --- | --- | --- |
| `events` | tableau de string | Ce que la session suit encore |

Erreurs : celles de `subscribe` pour `events` ; 111 quand `read` est à off.

## Notifications {#notifications}

### job {#job}

Le travail d'un `run` ou d'un `send` envoyé avec `announce` est entré dans la
file. Seule la session qui l'a envoyé la reçoit, et seulement si elle l'a
demandée :

| Paramètre | Type | Contenu |
| --- | --- | --- |
| `id` | number ou string | L'`id` du `run` ou du `send` |
| `job` | number | Le numéro du travail, pour `cancel` |

Elle arrive avant la réponse de la requête. Une ligne qui n'a rien à lancer n'a
pas de travail, donc pas de notification : sa réponse arrive tout de suite.

### event {#event}

Un événement a eu lieu dans la session. Ses `params` sont l'événement, voir
[Événements](#events) :

```json
{"jsonrpc":"2.0","method":"event","params":{"seq":5,"time":"2026-11-28T09:14:02.551Z","kind":"link-lost","link":"serial"}}
```

### Flux {#streams}

La notification d'un flux dit seulement qu'il a avancé ; ce sont les getters qui
donnent ce qui est nouveau. Chacune est envoyée au plus une fois par tour de
boucle, avec l'endroit où en est le flux à ce moment : une rafale d'octets donne
donc une seule notification, pas une par octet.

| Méthode | Paramètres | À lire ensuite |
| --- | --- | --- |
| `rx` | `newest` : la position que recevra le prochain octet reçu | `raw-since <offset>` |
| `tx` | `sent` : le nombre d'octets envoyés sur ce lien | Rien : ce n'est qu'un compteur |
| `history` | `newest` : le numéro que recevra la prochaine ligne du mode ligne | `history-since <line>` |
| `rows` | `newest` : le numéro que recevra la prochaine rangée du terminal à monter | `rows-since <row>` |

La dernière notification suffit : un programme peut oublier les plus anciennes
qu'il n'a pas encore traitées. Un programme qui suit un flux garde le numéro
jusqu'où il a lu et, à chaque notification, lit de là jusqu'à `newest`. Voir
[Pages](#pages), qui dit aussi quand les numéros repartent de 0.

## Événements {#events}

Les paramètres de chaque événement ont ces champs, puis ceux de son type :

| Champ | Type | Contenu |
| --- | --- | --- |
| `seq` | number | Le numéro de l'événement, à partir de 1, un de plus pour chaque événement de la session |
| `time` | string | Quand il a eu lieu, une [date](#times) |
| `kind` | string | Ce qui s'est passé, un des types ci-dessous |

`seq` compte tous les événements, que le programme suive leur type ou non : des
trous dans ce qu'une session reçoit sont donc normaux.

Un programme qui ne peut pas attendre de notifications lit les mêmes événements
avec les getters `event-log [from] [count] [kind]...` (les derniers) et
`event-log-since <seq> [count] [kind]...` (ceux après `seq`), à travers
`query` : 50 par défaut, 500 au plus, du plus ancien au plus récent, seulement
des types nommés s'il y en a. Leur valeur a `oldest` et `last` comme `subscribe`
les donne, `cut`, et `events`, chacun avec les paramètres de sa notification
`event`, un champ qui y vaut `null` étant absent. Le `cut` d'`event-log` dit que
de plus anciens manquent ; celui d'`event-log-since`, que certains après `seq`
ont disparu. Continuez à partir du `seq` du dernier événement, ou de `last` si
aucun n'est arrivé.

### La cause {#the-cause}

Les événements des actions qui touchent l'appareil ou le lien ont une `cause` :
qui l'a fait.

| Champ | Type | Contenu |
| --- | --- | --- |
| `kind` | string | `input` (une touche tapée), `command-line`, `key-binding`, `trigger`, `profile`, `client` (un programme), `link` (ce que l'ouverture du lien règle d'elle-même), ou `config` (ce qu'un rechargement des fichiers a réglé) |
| `name` | string | Le nom du trigger, du profil ou du programme. Absent pour les autres, et pour un programme qui n'a pas donné de nom |

### Événements avec une cause {#events-with-a-cause}

| Type | Champs |
| --- | --- |
| `line-settings` | `baud` (number), `framing` (string, comme `"8N1"`), `flow` (`"none"`, `"rtscts"` ou `"xonxoff"`) |
| `line-level` | `line` (`"dtr"` ou `"rts"`), `on` (boolean) |
| `break-sent` | `ms` (number) : combien de temps le break est tenu |
| `link-detached` | Aucun |
| `link-opening` | `label` (string) : le lien en cours d'ouverture. Ce qu'il en advient est un événement à part, avec cette `cause` |
| `setting-changed` | `setting` (string, comme `get` le nomme), `value` (boolean ou string, comme `get` la donne) |
| `replay-started` | `path` (string), `sessions` (number) : les sessions chargées d'un coup, `path` étant celui de la plus récente |
| `replay-stopped` | Aucun |
| `replay-control` | `control` (`"pause"`, `"resume"`, `"delay"` ou `"restart"`), `delay_ms` (number, pour `delay` seulement) |
| `transfer-started` | `direction` (`"send"` ou `"receive"`), `name` (string), `size` (number ou `null`), `protocol` (string ou `null`) |
| `mash-started` | `until` (string) : le texte qui y met fin |
| `recording-started` | `stream` (`"text"` ou `"full"`) |
| `triggers-armed` | `armed` (tableau de string) : les triggers armés après |
| `triggers-reset` | `name` (string) : le trigger dont le compteur est revenu à 0, absent si c'est le cas de tous |
| `trigger-added` | `name` (string), `armed` (boolean) : ajouté avec `trigger add`, ou un du même nom remplacé |
| `trigger-removed` | `name` (string) |
| `comment-added` | `offset` (number) : l'octet après lequel il vient, comme `raw-since` compte ; `text` (string) |
| `comments-cleared` | `count` (number) |
| `link-saved`, `link-deleted` | `name` (string) : le lien enregistré de `links.toml` |
| `session-named` | `name` (string) : absent quand le nom a été enlevé |
| `profiles-laid` | `profiles` (tableau de string) : la pile posée. Sa cause est `link` quand un lien enregistré s'est ouvert avec ses profils |
| `busy` | `busy` (boolean) : un programme dit qu'il est occupé, ou qu'il a fini |
| `narrate` | `text` (string) : ce qu'un programme dit faire, absent quand il s'est arrêté |
| `config-reloaded` | `settings` (tableau de string) : les réglages que les fichiers ont changés, chacun annoncé d'abord par son `setting-changed` avec la cause `config` |

Chacun a aussi `cause`, comme plus haut. Ils n'arrivent que si l'action a eu un
effet : un `trigger on` sans trigger, un enregistrement qui n'a pas démarré, un
lien qui n'a pas pu être enregistré ne publient rien.

### Le lien {#the-link}

| Type | Champs |
| --- | --- |
| `link-opened` | `label` (string), `how` (`"connected"`, `"reconnected"` ou `"switched"`) ; `cause`, comme plus haut : celle de `link-opening`, absente pour le démarrage et les nouvelles tentatives après une perte |
| `link-shared` | `label` (string), `holder` (string) : qui d'autre le tient |
| `link-not-opened` | `error` (string) ; `cause` quand l'arrêt d'un replay par quelqu'un a rouvert le lien |
| `reattach-failed` | `error` (string) ; `cause` : qui a rattaché |
| `open-failed` | `error` (string), `back` (string ou `null`) : le lien auquel on est revenu ; `cause` : qui a ouvert |
| `link-lost` | `link` (string) : son type, `"serial"`, `"tcp"` ou `"replay"`, comme `status` le donne ; `reason` (string) : l'erreur qui l'a fermé, absente pour une simple fermeture (l'appareil ou le serveur a raccroché) |
| `link-idle` | `secs` (number) : combien de temps rien n'est arrivé |
| `write-failed` | `link` (string) : son type, comme `link-lost` ; `error` (string) |
| `read-failed` | `link` (string) : son type, comme `link-lost` ; `error` (string) |
| `break-failed` | `error` (string) |
| `link-warning` | `text` (string) : ce que l'autre bout a dit de faux |

### Transferts et mash {#transfers-and-mash}

| Type | Champs |
| --- | --- |
| `sent` | `name` (string), `size` (number), `protocol` (string, `null` pour un envoi brut) |
| `file-received` | `name` (string), `size` (number) : un fichier d'un download |
| `received-file` | `name` (string), `size` (number), `folder` (string) : un download terminé avec un fichier |
| `received-files` | `count` (number), `size` (number), `folder` (string) : terminé avec plusieurs |
| `nothing-received` | Aucun |
| `transfer-stopped` | `direction` (`"send"` ou `"receive"`), `name` (string, vide pour un download YMODEM arrêté avant son premier fichier), `percent` (number) : jusqu'où un envoi est allé, `kept` (string) : le fichier partiel qu'un download garde, absent s'il n'y en a pas ; `why` (string). Le `cancel` d'un utilisateur donne un `why` `"cancelled"` et sa `cause` |
| `mash-done` | `until` (string) |
| `mash-stopped` | `why` (string) |

### La session {#the-session}

| Type | Champs |
| --- | --- |
| `trigger-fired` | `name` (string), `run` (string) : sa ligne de commande, `silent` (boolean) |
| `unhandled` | `kinds` (tableau de paires `[string, number]` : un type d'octets que le terminal a ignorés et son nombre), `more` (number) : les types laissés de côté |
| `device-copied` | `base64_len` (number) |
| `device-copy-failed` | `error` (string) |
| `shell-seen` | `key` (string) : la touche qui passe en mode terminal |
| `replay-finished` | Aucun |
| `session-restored` | `span` (string) : quand la session a tourné |
| `restore-failed` | `error` (string) |
| `restore-overflowed` | Aucun |
| `sessions-pruned` | `removed` (number) : les plus anciennes sessions supprimées ; `up_to` (string) : le jour où la plus récente d'entre elles a commencé, comme `"2026-10-12"`, absent quand son nom ne le dit pas ; `size` (number) : les octets qu'elles prenaient |
| `backup-off` | `error` (string) |
| `session-rolled` | `size` (number) : les octets atteints par la sauvegarde de session au-delà de `sessions.max_size`, une nouvelle ayant commencé |
| `captures-behind` | Aucun : le thread qui écrit la sauvegarde de session et l'enregistrement prend du retard (un disque qui ne répond pas) ; au-delà de 32 Mio en attente, ce qui arrive n'est pas sauvegardé |
| `captures-caught-up` | `lost` (number) : les octets reçus pendant le retard et non sauvegardés |
| `recording-stopped` | `cause`, comme plus haut, quand quelqu'un l'a arrêté ; absente quand un enregistrement complet s'est arrêté parce que l'appareil a changé |
| `group-loaded` | `sessions` (number) : les sessions demandées ; `unreadable` (number) : celles qui n'ont pas été lues ; `kept` (number) : celles dont des lignes sont encore dans l'historique du mode ligne ; `lines` (number) : ce que contient l'historique du mode ligne ; `line_cut` (boolean) : il manque quelque chose au mode ligne ; `terminal_rows` (number) : ce que garde le mode terminal ; `terminal_cut` (boolean) : il manque quelque chose au mode terminal. Sa notification est un avertissement quand il y a `line_cut` ou `unreadable` |
| `config-warning` | `text` (string) |
| `screen-warning` | `text` (string) |

### Le terminal {#the-terminal}

Ce que l'appareil règle en mode terminal, et la taille du terminal, arrivent
quand ils changent : ils sont comparés après chaque morceau reçu, donc un mode
activé puis désactivé dans un même morceau ne dit rien. Ils n'ont pas de
`cause`.

| Type | Champs |
| --- | --- |
| `terminal-mode` | `mode` (string), `on` (boolean). Les modes : `cursor-keys` (les touches curseur application, `APP` dans la barre d'état), `alternate-screen` (un programme plein écran tourne : sa sortie n'arrive pas en lignes). Les rapports de souris, le bracketed paste, les rapports de focus et de taille n'en ont pas : les shells changent le bracketed paste à chaque prompt |
| `title` | `title` (string) : le titre de fenêtre donné par l'appareil, absent quand il l'a effacé |
| `term-size` | `rows` (number), `cols` (number) : la nouvelle taille du terminal, venue de la fenêtre, de la taille automatique, de `resize` ou d'une restauration |

### Le popup {#the-popup}

Le popup affiché arrive quand il change : il est comparé après chaque action et
chaque tour, donc un popup ouvert et fermé dans une même action ne dit rien. Il
n'a pas de `cause`. Ce que l'utilisateur regarde par ailleurs (défilement, mode
copie, sélection, barre de recherche) n'a pas d'événement : lisez les flux
numérotés, ou demandez `selection`.

| Type | Champs |
| --- | --- |
| `popup` | `popup` (string) : le popup affiché, absent quand il s'est fermé. Un popup qui en remplace un autre arrive comme un seul événement. `restore` (la question de restauration) et `client-ask` (la commande d'un programme qui attend la réponse de l'utilisateur) retiennent les travaux jusqu'à sa réponse |

Les popups par leur nom : `help`, `settings`, `terminal-size`, `line-settings`,
`file-path`, `screenshot`, `device-disconnected`, `device-detached`,
`no-device`, `error`, `confirm-quit`, `menu`, `restore`, `sessions`,
`command-line`, `triggers`, `profiles`, `marks`, `notices`, `clients`, `query`,
`directory`, `link-form`, `delete-link`, `loading`, `client-ask`. `status` donne
aussi celui qui est affiché.

Une version future peut ajouter des types et des champs dans la même version
d'`api` : ignorez ceux que vous ne connaissez pas.

## Valeurs {#values}

### Types {#types}

La valeur d'un getter devient du JSON ainsi :

| Valeur | JSON |
| --- | --- |
| Un texte | Une string |
| Un nombre | Un number : un entier, ou avec des décimales pour une mesure (la valeur d'une courbe, `plots`) |
| Un on/off | Un boolean |
| Une liste | Un tableau |
| Des valeurs nommées | Un object, ses membres dans l'ordre du getter |
| Des octets | Une string, en base64 avec remplissage |

### Dates {#times}

Une date est une string en UTC, à la milliseconde : `"2026-11-28T09:14:02.551Z"`
(RFC 3339).

### Pages {#pages}

`raw`, `history` et `rows`, et leurs formes `-since`, donnent une page d'un
flux. Les octets ont des positions, les lignes et les rangées des numéros. Ils
commencent à 0 et grandissent au fur et à mesure ; `clear-history` et les octets
supprimés au-delà de `rx_bytes` ne les changent pas : un numéro désigne donc
toujours le même octet, la même ligne ou la même rangée. Chaque page a :

| Champ | Type | Contenu |
| --- | --- | --- |
| `oldest` | number | Le plus ancien encore gardé |
| `newest` | number | Celui que recevra le prochain : une forme `-since` à partir de lui donne la suite |
| `cut` | boolean | Il en manque avant le premier donné : supprimés avant votre demande, ou au-delà de `count` |

Puis le contenu propre à la page :

| Getter | Champs |
| --- | --- |
| `raw`, `raw-since` | `start` (number) : la position du premier octet, `bytes` (string, base64) |
| `history`, `history-since` | `entries` : chacune avec `line` (number), `time` (une date, si elle est connue), `text` (string) |
| `rows`, `rows-since` | `entries` : chacune avec `row` (number), `text` (string), `wrapped` (boolean) |

`matches` et `matches-bytes` ne sont pas des pages : ils donnent `total`
(number), `cut` (boolean) et `matches`, chacun avec `line` (number, comme
`history-since` compte) en mode ligne ou `row` (number, comme `rows-since`
compte) en mode terminal, `col` (number, en caractères à partir de 0) et `text`
(string, la ligne ou la rangée où il a été trouvé).

`raw-since <offset> [count]` donne jusqu'à `count` octets à partir d'`offset`,
4096 par défaut et 65536 au plus. Quand `offset` est plus ancien qu'`oldest`,
elle commence à `oldest` avec `cut` à true : les octets entre les deux ont
disparu. À `newest` ou au-delà, la page est vide. Pour lire tout ce qui est
nouveau, appelez-la depuis votre position jusqu'à ce que `start` plus la
longueur des octets atteigne `newest`. `history-since` et `rows-since` marchent
de la même façon, par numéros, 50 entrées par défaut et 500 au plus.

`raw-time <offset>` donne quand l'octet situé à `offset` est arrivé, comme une
[date](#times) : celle de la lecture qui l'a apporté, donc les octets d'une même
lecture la partagent. Des lectures à moins d'une milliseconde d'écart partagent
celle de la première. Un octet qui n'est plus gardé, ou pas encore arrivé, est
une erreur.

### L'état {#the-status}

`status` donne un object, avec ses membres dans cet ordre :

| Champ | Type | Contenu |
| --- | --- | --- |
| `link` | string | Le lien, comme la barre d'état le nomme |
| `kind` | string | `"serial"`, `"tcp"` ou `"replay"` |
| `state` | string | `"open"`, `"closed"` ou `"replay"` |
| `baud` | number | Le baud rate. Un replay donne celui de la session, si elle a été enregistrée depuis un port série |
| `framing` | string | Comme `"8N1"`, tel que la commande `framing` le prend. Présent avec `baud` |
| `flow` | string | `"none"`, `"rtscts"` ou `"xonxoff"`. Pas pendant un replay |
| `dtr`, `rts` | string | `"on"`, `"off"` ou `"unset"`, voir [DTR et RTS](command-line.md#dtr-and-rts). Pas pendant un replay |
| `mode` | string | `"line"` ou `"terminal"` |
| `encoding` | string | `"utf8"`, `"ascii"`, `"cp437"` ou `"latin1"`, comme `get encoding` le donne |
| `rx`, `tx` | number | Les octets reçus et envoyés |
| `recording` | string | `"text"`, `"full"` ou `"none"` |
| `session` | object ou string | La sauvegarde de session : `stem`, `folder`, `state` (`"running"`, ou `"paused"` par un replay) ; `"none"` s'il n'y en a pas |
| `transfer` | string | Le fichier en cours et où il en est, comme `"fw.bin at 40%"`, ou `"none"` |
| `profiles` | tableau | Les noms des profils posés |
| `popup` | string | Le popup affiché, par son nom, voir [Le popup](#the-popup), ou `"none"` |
| `jobs` | tableau | Chaque ligne en cours : `id`, `origin`, `name` (celui d'un trigger, d'un profil ou d'un client), `next` (sa prochaine commande), `left`, `wait` |

Un lien TCP raw ou telnet n'a ni `baud`, ni `framing`, ni `flow`, ni `dtr`, ni
`rts`.

### La sélection {#the-selection}

`selection`, et `select` dans les `values` d'un `run`, donnent la sélection du
mode copie :

| Champ | Type | Contenu |
| --- | --- | --- |
| `mode` | string | `"line"` ou `"terminal"` |
| `line_wise` | boolean | Elle prend des lignes entières |
| `from`, `to` | string | Ses extrémités, comme `select` les prend : `"120"` pour une ligne entière, `"120:4"` sinon, pour pouvoir les redonner à un `select` |
| `cut` | boolean | Le texte a été coupé après ses 500 premières lignes |
| `text` | string | Ce qu'une copie prendrait, ses lignes jointes par `\n` |

Les numéros sont ceux d'`history-since` en mode ligne et de `rows-since` en mode
terminal, où les rangées de l'écran suivent celles du scrollback. Hors du mode
copie, en mode copie sans sélection, et sur le panneau des octets bruts,
`selection` donne un object vide, `{}`.

### Quand les numéros repartent de zéro {#when-the-numbers-start-again}

Les flux appartiennent à ce que maxicom montre. Ils repartent de 0, avec `tx`,
quand cela change pour autre chose :

| Quand | Annoncé par l'événement |
| --- | --- |
| Un replay démarre à la place du lien | `replay-started` |
| Un replay recommence | `replay-control` avec `"restart"` |
| maxicom change d'appareil | `link-opened` avec `"switched"` |
| Un replay s'arrête : les flux du lien en direct reviennent où ils étaient | `replay-stopped` |

Le `newest` d'une notification peut donc être plus petit que le précédent. Un
programme qui garde son propre numéro s'en aperçoit avec la page : une forme
`-since` au-delà de `newest` donne une page vide dont le `start` est `newest`.
Prenez à chaque fois le `start` de la page comme numéro, plus ce qu'elle a
donné, et vous suivez le nouveau flux d'où il en est. Les numéros des
événements, `seq`, ne repartent jamais de zéro.

## Erreurs {#errors}

| Code | Signification | Vient de |
| --- | --- | --- |
| -32700 | La ligne n'est pas du JSON en UTF-8, ou dépasse 1 Mio. La connexion se ferme | N'importe quelle ligne |
| -32600 | Pas une requête : pas un object, un batch, `jsonrpc` différent de `"2.0"`, `method` qui n'est pas un texte, `params` qui n'est ni un object ni un tableau, `id` qui n'est ni un texte, ni un nombre, ni `null` | N'importe quelle ligne |
| -32601 | Cette méthode n'existe pas | N'importe quelle requête |
| -32602 | Mauvais paramètres : donnés par position, du mauvais type, absents, mauvais base64, un travail qui n'est pas à vous | Toutes les méthodes |
| 101 | Un guillemet non fermé dans la ligne de commande | `query`, `run` |
| 102 | Un mauvais échappement dans la ligne de commande | `query`, `run` |
| 103 | Une commande inconnue | `query`, `run` |
| 104 | Un argument manquant | `query`, `run` |
| 105 | Trop d'arguments | `query`, `run` |
| 106 | Un mauvais argument | `query`, `run` |
| 107 | Une commande a échoué pendant son exécution | `query`, `run`, `send` |
| 108 | Une commande de `[commands]` avec des arguments | `query`, `run` |
| 110 | `query` a reçu autre chose qu'un seul getter | `query` |
| 111 | Refusé par les niveaux de `[api]`, ou une commande qui a besoin de vous au clavier | `query`, `subscribe`, `unsubscribe`, `run`, `send` |
| 112 | Vous avez refusé la commande, ou n'avez pas répondu à temps | `run`, `send` |
| 113 | Le travail a été annulé | `run`, `send` |

Les codes à partir de 101 arrivent avec le même message que celui que la ligne
de commande vous montrerait. Ils ne changent pas dans une même version d'`api` ;
les messages, si.

## Limites {#limits}

| Limite | Valeur |
| --- | --- |
| Une ligne, saut de ligne compris | 1 Mio |
| Événements gardés pour `since` | Les 1000 derniers |
| Octets dans une page `raw` ou `raw-since` | 65536 (4096 par défaut) |
| Entrées dans une page `history` ou `rows` | 500 (50 par défaut) |
| Octets reçus gardés | `rx_bytes` dans `config.toml` |
| Attente de votre réponse au popup de question | `ask_timeout` dans `[api]`, 30 secondes par défaut |
| Fréquence à laquelle maxicom traite les requêtes et envoie les notifications | À chaque tour de sa boucle, environ 10 ms |

## Versions {#versioning}

`hello` donne la version du protocole dans `api`, 1 aujourd'hui. Un changement
qui peut casser un programme écrit pour une version donne la suivante : une
méthode, un champ ou un code d'erreur supprimé ou dont le sens change. De
nouvelles méthodes, de nouveaux types d'événements, de nouveaux champs et de
nouveaux getters peuvent arriver dans la même version : ignorez donc ce que vous
ne connaissez pas. Vérifiez `api` avant tout le reste.
