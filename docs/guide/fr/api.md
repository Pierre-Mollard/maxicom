# API {#api}

D'autres programmes peuvent piloter maxicom : un script qui attend un prompt de
boot et y répond, un banc de test qui lit ce que la carte a affiché, un outil IA
qui envoie une commande et lit la réponse. Ils se connectent à un socket local
et échangent des messages JSON avec le maxicom que vous voyez à l'écran.

L'API utilise les mêmes commandes que la [ligne de commande](command-line.md).
Un programme lit l'état avec les getters (`status`, `raw-since`,
`history-since`...), et lance des commandes comme vous les tapez. Il n'y a pas
un deuxième jeu de commandes à apprendre. Les agents IA y accèdent avec
`maxicom mcp`, voir [Agents IA (MCP)](mcp.md).

## L'activer {#turning-it-on}

L'API est désactivée par défaut. Activez-la dans `config.toml`, puis rechargez
la configuration (`Ctrl-a r`) ou relancez maxicom :

```toml
[api]
enabled = true
```

Ce qu'un programme peut faire une fois connecté dépend de vous : voir
[Permissions](#permissions) plus bas et les [réglages `[api]`](settings.md#api).

## Où elle écoute {#where-it-listens}

Chaque maxicom écoute sur son propre socket, nommé d'après son identifiant de
processus :

| Système | Socket |
| --- | --- |
| Linux | `$XDG_RUNTIME_DIR/maxicom/maxicom-<pid>.sock` |
| Linux sans `$XDG_RUNTIME_DIR`, macOS | `maxicom-<uid>/maxicom-<pid>.sock` dans le dossier temporaire (`/tmp`, ou `$TMPDIR` sous macOS) |
| Windows | Le named pipe `\\.\pipe\maxicom-<pid>` |

Seul votre utilisateur peut se connecter. Sous Linux et macOS, le dossier vous
appartient et personne d'autre ne peut y entrer ; maxicom refuse un dossier qui
appartient à un autre utilisateur ou dans lequel il peut écrire. Sous Windows,
le pipe n'accepte que votre compte et, dans l'autre sens, `maxicom cli` et
`maxicom mcp` ne parlent qu'à un pipe servi par un processus de votre compte :
le pipe d'un autre utilisateur nommé comme celui de maxicom est ignoré.

Pour trouver les maxicom en cours, lancez `maxicom cli list`, ou listez le
dossier des sockets (ou les pipes dont le nom commence par `maxicom-` sous
Windows). Le fichier de socket laissé par un maxicom tué refuse la connexion, et
le prochain maxicom qui démarre le supprime.

Un programme sur un autre ordinateur atteint l'API par SSH ; maxicom n'ouvre
jamais de port réseau. Voir [Depuis un autre
ordinateur](#from-another-computer).

## Depuis le shell : maxicom cli {#from-the-shell-maxicom-cli}

`maxicom cli` pilote un maxicom en cours depuis un autre terminal, un script ou
un outil IA, une action par appel, comme les commandes `tmux`. Il se connecte,
envoie sa requête, affiche la réponse et se termine avec un code qui dit comment
cela s'est passé.

Flasher une carte pendant que maxicom garde son écran :

```sh
maxicom cli detach && idf.py flash; maxicom cli attach
```

`detach` et `attach` touchent l'appareil : ils demandent donc `device = "on"`
dans `[api]`, voir [Permissions](#permissions). Le script
[`esp32-flash.sh`](extras.md#flashing-an-esp32) fait la même chose, puis
redémarre la carte : copiez-le et adaptez-le.
[`with-port.sh`](extras.md#lending-the-port-to-a-command) le fait autour de
n'importe quelle commande.

### Lancer une ligne de commande {#running-a-command-line}

Tout ce qui suit `maxicom cli` et n'est pas une de ses propres actions est une
ligne de commande, lancée comme si vous la tapiez sur la [ligne de
commande](command-line.md) de maxicom :

```sh
maxicom cli status
maxicom cli get baud
maxicom cli 'send "reboot\r"; wait-for-ms 5000 login:'
```

L'appel attend la fin de la ligne : un `sleep`, un `wait-for` ou un `attach` la
retient. Il affiche ensuite ce que les commandes ont dit et les valeurs des
getters, comme le popup de réponse. Avec plusieurs getters, chaque valeur vient
sous le getter tel qu'il a été lancé, comme `get local-echo`.

Ctrl-C pendant l'attente ferme la connexion, et maxicom annule le travail. Pour
lancer une longue ligne et continuer, mettez l'appel en arrière-plan avec le `&`
du shell.

### Guillemets et plusieurs commandes {#quotes-and-several-commands}

Deux lecteurs passent sur ce que vous tapez : d'abord votre shell, puis la ligne
de commande de maxicom. Le shell sépare les mots et retire ses propres
guillemets, et un `;` sans guillemets termine la commande du shell, pas celle de
maxicom :

```sh
maxicom cli get local-echo; get timestamps
```

Ici, maxicom ne lance que `get local-echo`. Puis le shell lance un programme à
lui nommé `get`, qui n'existe sans doute pas. `&`, `|`, `>` et `#` appartiennent
au shell de la même façon.

Le plus simple pour éviter les surprises est de mettre toute la ligne entre
guillemets simples. Le shell la transmet alors d'un bloc, et maxicom la lit
exactement comme si vous la tapiez sur sa ligne de commande, avec les `;`, les
guillemets doubles et les échappements :

```sh
maxicom cli 'get local-echo; get timestamps'
maxicom cli 'send "reboot\r"; wait-for-ms 5000 login:'
```

Sans les guillemets, maxicom reçoit les mots séparés par le shell. Il garde
chacun entier, même avec un espace dedans : un texte protégé pour le shell reste
donc un seul argument. Un `;` ne sépare deux commandes que s'il est un mot à lui
seul, protégé pour le shell en `';'` ou `\;` :

| Vous tapez | maxicom lance |
| --- | --- |
| `maxicom cli 'get local-echo; get timestamps'` | `get local-echo`, puis `get timestamps` |
| `maxicom cli get local-echo ';' get timestamps` | Les deux mêmes commandes |
| `maxicom cli get local-echo; get timestamps` | `get local-echo` seulement : le shell lance lui-même `get timestamps` |
| `maxicom cli get local-echo\; get timestamps` | `get` avec `local-echo;`, `get` et `timestamps` : refusé, un `;` collé à un mot en fait partie |
| `maxicom cli notify info "hello world"` | `notify info` avec le texte `hello world` |
| `maxicom cli notify info hello world` | `notify info` avec `hello` et `world` : refusé, trop d'arguments |
| `maxicom cli send 'reboot\r'` | `send` avec `reboot` et un retour chariot : l'échappement est celui de maxicom |

`--json` affiche la réponse comme l'API la donne, le `result` de
[`run`](protocol.md#run) ou son `error`, sur une seule ligne.

`-q` (ou `--quiet`) enlève ce que disent les commandes, comme `Narration
shown`, pour garder propre la sortie d'un script. Les valeurs demandées, les
erreurs et les [codes de sortie](#exit-codes) restent. Il ne change rien avec
`--json` :

```sh
maxicom cli -q narrate "flashing"    # n'affiche rien
maxicom cli -q get baud              # affiche 115200
```

### Choisir le maxicom {#choosing-the-maxicom}

Avec un seul maxicom en cours, `maxicom cli` lui parle. S'il y en a plusieurs,
désignez-en un avec `--instance`, par son identifiant de processus, le nom de
son lien enregistré ou son adresse :

```sh
maxicom cli --instance board status
maxicom cli --instance /dev/ttyUSB1 status
maxicom cli --instance 48213 status
```

Les options viennent avant l'action. `maxicom cli list` montre les maxicom en
cours :

```text
  PID  LINK                  SINCE
48213  board (/dev/ttyUSB0)  2026-11-27 17:25:32
48377  tcp://10.0.0.7:4000   2026-11-27 18:02:10
```

Un maxicom qui accepte la connexion mais ne répond pas en une seconde est listé
comme `not answering`. Avec `--json`, `list` affiche le `hello` de chacun dans
un tableau JSON, avec le chemin de son socket dans `location`.

`--socket <path>` évite la recherche et atteint le maxicom qui écoute à ce
chemin, par exemple [le banc comme un socket
local](#the-bench-as-a-local-socket). La variable `MAXICOM_SOCKET` fait la même
chose pour tous les appels. Sans aucun des deux, `maxicom cli` cherche les
maxicom en cours sur cet ordinateur, comme plus haut.

### Qui appelle {#who-calls}

Chaque appel est une connexion à part, mais maxicom montre les appels faits
depuis un même terminal comme un seul client, qui porte son nom :
`'maxicom-cli' (pts/10)`. Les scripts lancés dans ce terminal en font partie.
Les appels faits sans terminal, par un agent, une tâche cron ou SSH avec une
commande, sont tous `(no terminal)`.

`--caller <name>` donne un autre nom, tout comme la variable `MAXICOM_CALLER`,
pour tous les appels d'un script :

```sh
export MAXICOM_CALLER=flash
maxicom cli detach && idf.py flash; maxicom cli attach
```

Ce qu'un script dit avec [`narrate`](#narration) et
[`busy on`](#working-on-the-board) reste d'un appel à l'autre, jusqu'à ce
qu'il y mette fin ou ne fasse aucun appel pendant `client_idle`. Un script peut
tout effacer quand il s'arrête, quelle que soit la raison :

```sh
trap 'maxicom cli drop' EXIT
maxicom cli narrate "erasing"
idf.py erase-flash
maxicom cli narrate "flashing"
idf.py flash
```

`maxicom cli drop` efface tout de suite l'état occupé et la narration de
l'appelant, et son prochain appel est annoncé de nouveau. Avec
`--caller <name>`, il s'applique à cet appelant, depuis n'importe quel terminal.
Il n'arrête pas ses appels encore en cours.

Sous Linux, le nom est celui du terminal, ou `shell` et un numéro quand ce
n'est pas un pty, comme sous macOS. Sous Windows, tous les appels sans nom sont
`(shared)`.

### Suivre les événements {#following-the-events}

`maxicom cli events` affiche les [événements](protocol.md#events) au moment où
ils arrivent, un objet JSON par ligne, jusqu'à ce que maxicom quitte ou que vous
l'arrêtiez. Nommez des types pour ne recevoir que ceux-là :

```sh
maxicom cli events link-lost link-opened | while read -r event; do
    notify-send "board" "$event"
done
```

Quand le programme qui le lit s'arrête, comme `head`, `events` se termine sans
bruit.

### Lire les octets reçus {#reading-the-bytes-received}

`maxicom cli rx` écrit les octets reçus tels qu'ils sont arrivés, à partir du
plus ancien encore gardé. Il finit en disant sur stderr à quelle position
reprendre la prochaine fois : un script peut donc interroger régulièrement sans
recevoir un octet deux fois (`-q` enlève ce message) :

```sh
maxicom cli rx --since 1024
```

| Option | Effet |
| --- | --- |
| `--since <offset>` | Commence à cette position. Les octets déjà disparus sont signalés sur stderr |
| `--follow` | Écrit ensuite les nouveaux octets au fur et à mesure, jusqu'à ce que maxicom quitte |
| `--hex` | Écrit un dump hexa, chaque ligne commençant par sa position |

Avec `--json`, chaque page est affichée comme [`raw-since`](protocol.md#pages)
la donne, avec ses positions `start` et `newest`.

### Codes de sortie {#exit-codes}

| Code | Signification |
| --- | --- |
| 0 | Terminé |
| 1 | Une commande a échoué, y compris un `wait-for` qui a dépassé son temps |
| 2 | L'appel est illisible, ou nomme un type d'événement qui n'existe pas |
| 3 | Aucun maxicom à qui parler : aucun en cours, aucun qui corresponde à `--instance`, ou plusieurs |
| 4 | Refusé par les niveaux de `[api]`, ou par vous dans le popup |
| 5 | Le travail a été annulé dans maxicom : votre `cancel`, `disconnect-clients` |
| 6 | maxicom a quitté avant la fin de l'appel |

Ctrl-C donne le 130 habituel du shell.

## Depuis un autre ordinateur {#from-another-computer}

maxicom peut tourner sur un banc de test (bench), l'ordinateur où la carte est
branchée, et être piloté depuis le vôtre. C'est SSH qui transporte tout : il
vous identifie et chiffre le trafic, et maxicom n'ouvre jamais de port réseau.
maxicom ne lance pas non plus SSH : c'est vous qui lancez `ssh`, et le maxicom
du banc sert ce qui arrive par là.

Sur le banc, l'API doit être activée dans son propre `config.toml`, et ce sont
ses [permissions](#permissions) qui comptent : une commande envoyée depuis votre
ordinateur est la commande d'un programme pour le maxicom du banc, avec les
niveaux `read`, `control` et `device` du banc.

Il y a deux façons d'entrer : `maxicom cli` pour vous, une action à la fois, et
`maxicom api` pour les programmes qui gardent une session ouverte. Si personne
n'est devant l'écran du banc, lancez-y maxicom avec `--headless` : voir
[Headless](headless.md).

### La CLI par SSH {#the-cli-over-ssh}

Chaque appel à `maxicom cli` est indépendant : ssh peut donc le lancer sur le
banc et ramener ce qu'il affiche et son code de sortie :

```sh
ssh bench maxicom cli status
ssh bench maxicom cli rx --follow > boot.log
```

Attention aux guillemets. ssh joint ses arguments avec des espaces et les donne
au shell du banc, qui les relit une fois de plus. Une ligne entre guillemets
simples de votre côté arrive sur le banc sans eux, et un `;` y termine la
commande du shell du banc :

```sh
ssh bench maxicom cli 'get baud; status'      # c'est le banc qui lance `status` lui-même
ssh bench "maxicom cli 'get baud; status'"    # une paire de guillemets de plus : ça marche
```

Une petite fonction shell sur votre ordinateur fait cette protection pour vous :
les règles de [Guillemets et plusieurs commandes](#quotes-and-several-commands)
restent alors les mêmes que sur le banc (ou évitez complètement le shell du banc
avec [un socket local](#the-bench-as-a-local-socket)) :

```sh
# bash, dans ~/.bashrc
bench() { ssh bench maxicom cli "$(printf '%q ' "$@")"; }
# zsh, dans ~/.zshrc
bench() { ssh bench maxicom cli "${(q)@}"; }
```

```sh
bench status
bench 'send "reboot\r"; wait-for-ms 5000 login:'
bench rx --follow > boot.log
```

Chaque appel ouvre sa propre connexion SSH, une fraction de seconde. SSH peut en
garder une ouverte et la partager entre les appels, qui répondent alors
aussitôt. Dans `~/.ssh/config`, sur votre ordinateur :

```text
Host bench
    ControlMaster auto
    ControlPath ~/.ssh/cm-%C
    ControlPersist 10m
```

Le premier appel ouvre la connexion et laisse un socket à `ControlPath` ; les
suivants passent par lui sans s'identifier à nouveau, et il reste ouvert 10
minutes après le dernier. ssh remplace `%C` par un hash de l'utilisateur, de la
machine et du port : chaque destination a donc son propre socket, avec un nom
court, car le chemin d'un socket ne peut pas dépasser environ 100 caractères.
`ssh -O exit bench` ferme une connexion partagée bloquée.

### Les programmes par SSH : maxicom api {#programs-over-ssh-maxicom-api}

`maxicom api` est fait pour un programme : un script Python, le serveur MCP d'un
outil IA. Il trouve le maxicom du banc comme `maxicom cli` (`--instance` et
`--socket` compris), puis passe les octets dans les deux sens : ce que le
programme écrit sur son stdin va à maxicom, les réponses et les notifications de
maxicom sortent sur son stdout. Le programme le lance à travers ssh :

```sh
ssh bench maxicom api
```

Ce qui passe est l'API elle-même : des [messages JSON-RPC](protocol.md), un par
ligne, que le programme écrit et lit. `maxicom api` ne les lit pas : ce doivent
donc être des requêtes valides, comme sur le socket.

C'est une seule session, comme une connexion au socket. Fermer son stdin la
termine, et maxicom annule les travaux que la session avait lancés, comme pour
un programme qui se déconnecte. Pour cette raison, une requête envoyée avec
`echo` est annulée aussitôt : pour lancer une seule commande, utilisez
`maxicom cli`.

| Code de sortie | Signification |
| --- | --- |
| 0 | stdin fermé, ou le programme qui lit stdout a disparu |
| 3 | Aucun maxicom à atteindre, comme pour `maxicom cli` |
| 6 | maxicom a quitté |

Le [client Python](#a-python-client) le lance pour vous avec
`Client.command(["ssh", "bench", "maxicom", "api"])`.

### La CLI et les programmes ensemble {#the-cli-and-programs-together}

Les appels de la CLI et les sessions des programmes atteignent tous le même
maxicom, chacun comme un programme à part. Un script peut garder une session
ouverte et suivre les événements, pendant que vous envoyez des commandes avec
`bench ...` depuis un autre terminal. La session voit les actions de vos appels
dans ses événements, chacune avec sa cause, et les travaux de chaque connexion
tournent côte à côte avec ceux de l'utilisateur du banc, comme l'explique
[run](protocol.md#run).

Ce qui appartient à une connexion y reste. Un `cancel` n'arrête que les travaux
de l'appel ou de la session d'où il vient. Avec `ask`, le maxicom du banc pose
la question pour chaque appel de la CLI, car chacun est une nouvelle connexion,
alors que le « toujours » d'une session dure jusqu'à sa fermeture. Pour piloter
le banc sans personne devant son écran, mettez-y les niveaux à `on` : une
question sans réponse est refusée après `ask_timeout`. Un maxicom
[headless](headless.md) traite `ask` comme `off`.

### Le banc comme un socket local {#the-bench-as-a-local-socket}

Avec un socket sur votre ordinateur qui mène au banc, `maxicom cli` et les
programmes atteignent le maxicom du banc comme s'il tournait ici : `--socket` ou
`MAXICOM_SOCKET` le leur indiquent. [socat](http://www.dest-unreach.org/socat/)
en crée un, et lance `ssh bench maxicom api` à chaque connexion :

```sh
socat UNIX-LISTEN:/tmp/bench.sock,fork EXEC:'ssh bench maxicom api' &
export MAXICOM_SOCKET=/tmp/bench.sock

maxicom cli status
maxicom cli 'get baud; status'
maxicom cli rx --follow > boot.log
```

Chaque appel a sa propre session SSH et son propre `maxicom api` sur le banc :
il se comporte donc comme sur le banc lui-même :

- La ligne voyage dans les messages de l'API, donc le shell du banc ne la lit
  jamais : les [guillemets](#quotes-and-several-commands) marchent comme pour un
  appel local, sans fonction pour les protéger à nouveau.
- `maxicom api` cherche le maxicom du banc à chaque appel : si maxicom y
  redémarre, le socket mène toujours à lui.
- Ctrl-C, `cancel` et le popup de question ne concernent que cet appel.
- Avec la [connexion partagée](#the-cli-over-ssh) de `~/.ssh/config`, les appels
  ne s'identifient pas à nouveau et répondent aussitôt.

socat est dans la plupart des distributions Linux et dans Homebrew ; le socket
demande un ordinateur Linux ou macOS de votre côté, mais le banc peut être
n'importe lequel. Arrêter socat (`kill %1`, ou fermer son terminal) fait
disparaître le socket.

ssh peut aussi transférer directement le fichier de socket du banc, sans socat,
si le banc est sous Linux ou macOS :

```sh
sock=$(ssh bench maxicom cli --json list | jq -r '.[0].location')
ssh -fN -o StreamLocalBindUnlink=yes -L /tmp/bench.sock:"$sock" bench
```

Ce chemin contient l'identifiant de processus du maxicom du banc : il faut donc
refaire ce transfert chaque fois que maxicom y redémarre.

## Le protocole {#the-protocol}

Les messages sont en [JSON-RPC 2.0](https://www.jsonrpc.org/specification), un
par ligne : chacun est un objet JSON sur une seule ligne, terminé par un saut de
ligne. Un programme envoie des requêtes, chacune avec une `method`, ses `params`
donnés par leur nom et un `id` ; maxicom répond avec le même `id`, et un
`result` ou un `error` :

```json
{"jsonrpc":"2.0","id":1,"method":"query","params":{"command":"get local-echo"}}
{"jsonrpc":"2.0","id":1,"result":false}
```

| Méthode | Effet |
| --- | --- |
| `hello` | Dit qui est ce maxicom, et ce que le programme peut faire |
| `query` | Lance un getter et donne sa valeur tout de suite |
| `run` | Lance une ligne de commande comme un travail, et répond quand il se termine |
| `send` | Envoie des octets bruts, donnés en base64 |
| `cancel` | Arrête les travaux de cette connexion |
| `subscribe` | Demande des notifications : événements, octets reçus et envoyés, nouvelles lignes et rangées |
| `unsubscribe` | Arrête certaines notifications, ou toutes |

[Protocole de l'API](protocol.md) spécifie tout : le découpage des messages,
chaque méthode avec ses paramètres et son résultat, les notifications, chaque
type d'événement avec ses champs, les valeurs, les erreurs et les limites.

## Dans l'interface {#in-the-tui}

Quand des programmes utilisent l'API, l'écran montre ce qu'ils font : un script
ou un agent n'agit donc jamais sur votre session dans votre dos. Tout ce qu'ils
allument est dans la couleur [`api`](theme.md#palette) du thème, violette par
défaut.

| Vous voyez | Quand |
| --- | --- |
| Une notification avec une bordure violette, `API client 'py' connected` | Un programme envoie sa première requête après `hello` |
| `API 2` au bout à droite de la [barre d'état](status-bar.md) | Des programmes sont connectés, en gras quand l'un agit ou lit |
| Le badge du mode animé, des comètes autour du cadre de l'historique et de celui de la saisie | Un programme est au travail : sa commande tourne, il en a lancé une ou lu quelque chose dans la dernière seconde, ou il a dit qu'il est occupé |
| Un popup violet en haut de la vue, qui commence par le nom du programme | Le programme raconte ce qu'il fait |
| Une notification dans la boîte du programme | Il vous a prévenu, ou a dit qu'il a fini et comment |
| Une lettre de marque violette | Un programme a posé la marque |

### Arrivée et départ {#connecting-and-leaving}

Un programme apparaît à sa première requête après `hello`, sous le nom donné
par ce `hello` : un programme qui vérifie seulement que maxicom tourne ne montre
donc rien. Chaque nom a sa boîte de notification. `maxicom cli` se connecte à
chaque appel : sa connexion est donc annoncée une fois par
[appelant](#who-calls), pas à chaque appel, et son départ ne l'est pas. Un
appelant resté sans appel pendant `client_idle` dans
[`[api]`](settings.md#api), dix minutes par défaut, est annoncé de nouveau.

Un programme qui part pendant que sa boîte est encore affichée
n'ajoute rien, que la boîte dise qu'il est connecté ou montre un message de sa
part ; un qui part plus tard, comme la session d'un agent, dit `disconnected`
dans sa boîte. Un `notify` d'un programme va aussi dans sa boîte. Les deux vont
dans l'[historique des notifications](notifications.md#reading-them-again).

### Au travail {#at-work}

`API 2`, dans la barre d'état, compte les programmes connectés et ne prend pas
de place quand il n'y en a pas. Ses conditions sont à votre disposition dans
votre propre barre : `clients` et `client_active`, voir
[Conditions](status-bar.md#conditions).

Tant qu'un programme est au travail, tout bouge ensemble : sa commande tourne
(un `send`, un `sleep`, un `wait-for`, une commande pour laquelle on vous
demande), ou il en a lancé une, demandé une valeur ou s'est abonné dans la
dernière seconde. Le badge du mode [s'anime](status-bar.md#sweep), même
par-dessus les couleurs du préfixe et du mode copie. Le cadre de l'historique,
ou celui du terminal en mode terminal, prend la couleur `api`, s'éclaircit et
s'assombrit lentement, avec sur chaque côté une comète brillante qui va d'un
coin à l'autre, par-dessus son titre et sa barre de défilement, au même rythme
que le badge ; en mode ligne, le cadre de la saisie en dessous aussi. Les cadres
demandent que les bordures soient activées.

Les animations dessinent l'écran 25 fois par seconde tant qu'elles sont
visibles, et pas du tout sinon. `animations = false` dans
[`[ui]`](settings.md#ui) les désactive ; le bloc `API 2` et les couleurs
restent.

### Travailler sur la carte {#working-on-the-board}

Un agent travaille par à-coups : un appel, quelques secondes de réflexion,
l'appel suivant. Entre deux appels, les animations s'arrêteraient, et vous ne
pourriez pas distinguer un agent au milieu d'un test d'un agent qui a fini. Un
programme peut donc dire qu'il est occupé aussi longtemps qu'il l'est :

| Commande | Effet |
| --- | --- |
| `busy on` | Garde les animations entre les appels du programme |
| `busy off` | Dit qu'il a fini : les animations s'arrêtent avec son dernier appel |
| `busy off [level] <outcome>` | Dit qu'il a fini et comment cela s'est passé, dans la boîte de notification du programme : `busy off warn "2/3 panics recovered"` |

Le niveau du résultat est `info` quand le premier mot n'est ni `info`, ni
`success`, ni `warn`, ni `error`. Il reste dans la boîte du programme après son
départ, et dans l'[historique des
notifications](notifications.md#reading-them-again).

maxicom y met fin lui-même pour un programme qui se déconnecte (la fin
d'un appel `maxicom cli` [ne compte pas](#who-calls)), ou qui ne
fait aucun appel pendant `client_idle`, dans [`[api]`](settings.md#api), dix
minutes par défaut : un agent planté ne reste donc pas affiché comme occupé. Sa
boîte le dit. Le popup des clients montre `busy` sur la ligne du programme,
et `query clients` donne `busy` pour chacun.

Un programme occupé ne change rien d'autre : vous pouvez taper, envoyer et
lancer des commandes comme d'habitude. Pour arrêter un agent, arrêtez-le là où
il tourne (Esc dans Claude Code), ou déconnectez-le avec `d` dans le popup des
clients.

### Narration {#narration}

Un programme peut aussi vous dire ce qu'il fait, en quelques mots :

| Commande | Effet |
| --- | --- |
| `narrate <text>` | Montre le texte dans un popup en haut de la vue, après le nom du programme ; un nouveau `narrate` le remplace |
| `narrate off` | Enlève le popup |

Le popup est centré au-dessus de l'historique, ou du terminal en mode terminal,
sur une teinte douce de la couleur `api`. Il ne prend aucune touche ni aucun
clic : la vue en dessous marche comme d'habitude. Chaque programme qui raconte a
son popup, trois au plus, l'un sous l'autre. Le texte tient sur une ligne, 200
caractères au plus. S'il est plus long que le popup, il reste immobile 2
secondes, puis défile et revient au début ; avec `animations = false`, il est
coupé.

Le popup disparaît aussi quand le programme dit `busy off`, se
déconnecte (la fin d'un appel `maxicom cli` [ne compte pas](#who-calls)), ou ne
fait aucun appel pendant `client_idle`.
`narration_banner = false` dans [`[ui]`](settings.md#ui) le cache ; la barre
d'état montre toujours le programme au travail. Le popup des clients montre le
texte sur la ligne du programme, et `query clients` le donne dans `narration`.

`busy` et `narrate` ne demandent que le niveau `read` : ils ne changent que ce
que vous voyez, et lancés par vous ou un trigger, ils donnent un avertissement.

### Leurs marques {#their-marks}

Une marque posée par un programme, avec `mark a` dans un `run`, s'affiche dans
la couleur `api` : sa lettre, son repère sur la barre de défilement, le
clignotement quand on y saute. Le [popup des marques](marks.md#the-marks-popup)
donne le nom du programme avant la ligne, et la valeur `marks` un champ
`client`. Une marque que vous reposez sur la même lettre devient la vôtre.

### Le popup des clients {#the-clients-popup}

`clients` sur la ligne de commande, ou un clic sur `API n` dans la barre d'état,
ouvre la liste des programmes connectés. Sa première ligne dit ce que tous les
programmes peuvent faire, selon vos [niveaux `[api]`](#permissions). Puis vient
une ligne par programme : son nom (donné par son `hello`, avec son appelant s'il en
a un, sinon `client` et le numéro de sa connexion), quand il s'est connecté, `idle` ou le travail en cours
et ce qu'il attend, sa dernière commande et quand, et ce que vous l'avez
autorisé à faire avec Always.

En plus des [touches des popups](popups.md), `d` (ou Delete, ou le bouton
Disconnect) demande avant de déconnecter le programme sélectionné : `y` ou Enter
le déconnecte, ses commandes sont arrêtées et sa connexion fermée, et `n` ou Esc
le garde. Les autres restent connectés ; `disconnect-clients` les déconnecte
tous.

Un programme obtient la même liste comme une valeur avec `query clients` : le
`conn`, le `name`, le `caller`, le `since`, les `jobs` (`id` et `wait`), le `last` et le
`last_time`, et le `always` de chacun.

## Permissions {#permissions}

C'est vous qui décidez de ce que les programmes peuvent faire, dans la section
`[api]` de `config.toml`. Un programme ne peut pas changer ces réglages : vous
seul le faites, dans ce fichier. Chaque commande appartient à l'un de ces trois
niveaux :

| Niveau | Concerne | Défaut |
| --- | --- | --- |
| `read` | `query`, `subscribe` et `unsubscribe` : lire l'état ; `busy` et `narrate`, qui ne changent que ce que vous voyez | `on` |
| `control` | Les commandes qui changent maxicom lui-même : la vue, les marques, les réglages, l'enregistrement | `on` |
| `device` | Les commandes qui touchent l'appareil ou le lien : envois, DTR et RTS, réglages de ligne, ouverture d'un lien, replays, transferts de fichiers, triggers et profils | `off` |

`off` refuse, `on` autorise. `control` et `device` acceptent aussi `ask` :
chaque commande vous montre le popup de l'API, avec le nom du programme et la
commande, pour l'autoriser une fois, autoriser toutes les commandes du même type
de ce programme jusqu'à sa déconnexion, ou la refuser. Chaque appel à
`maxicom cli` est une connexion à part : avec `ask`, chaque appel pose donc la
question. Pour écrire des scripts, mettez le niveau à `on`. Sans réponse au bout
de `ask_timeout` (30 secondes par défaut), la commande est refusée. Voir
[Questions](popups.md#questions) pour les touches du popup.

`set answer-queries` compte comme `device` : une fois activé, maxicom répond
tout seul aux requêtes de l'appareil.

`trigger add` compte comme ce que sa ligne de commande atteint, au moins
`control` : le trigger lance cette ligne plus tard, tout seul, donc un trigger
qui envoie demande `device`. `trigger remove` compte comme `control`. Voir
[Ajouter des triggers pendant
l'exécution](triggers.md#adding-triggers-at-runtime).

Pour savoir quel niveau demande une commande, interrogez `commands` avec son
nom : son `access` dit `read`, `control` ou `device`. `hello` donne ses niveaux
au programme.

Un rechargement applique les nouveaux niveaux aux programmes déjà connectés.
`disconnect-clients` déconnecte tous les programmes d'un coup, et votre propre
`cancel` arrête aussi leurs travaux, voir [Attendre et
arrêter](command-line.md#waiting-and-stopping).

## Un client Python {#a-python-client}

Le dépôt de maxicom contient un client Python, `examples/python/maxicom.py`, un
seul fichier qui n'utilise que la bibliothèque standard de Python. Il trouve les
maxicom en cours, associe les réponses aux requêtes, suit les octets et les
événements au fur et à mesure, et attend une regex dans ce que l'appareil
envoie :

```python
import maxicom

# ou celui d'un autre ordinateur : maxicom.Client.command(["ssh", "bench", "maxicom", "api"])
with maxicom.Client.connect() as client:
    client.call("hello", {"client": "bench"})
    client.watch()
    client.send(b"version\r")                   # demande device = "on" ou "ask"
    print(client.expect(rb"v\d+\.\d+").group().decode())
```

[Scripts](scripting.md) l'explique, avec trois scripts de démonstration à côté.

`scripts/api_request.py` envoie des lignes brutes depuis un shell, pour essayer
des choses à la main :

```sh
./scripts/api_request.py --list
./scripts/api_request.py hello
./scripts/api_request.py '{"jsonrpc":"2.0","id":1,"method":"run","params":{"command":"status"}}'
```
