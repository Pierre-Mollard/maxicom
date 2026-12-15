# Scripts {#scripting}

Un script pilote de l'extérieur un maxicom en cours, avec son [API](api.md). Il
peut redémarrer une carte, attendre son prompt, y répondre et lire ce qui
revient, pendant que vous regardez la même session à l'écran. Il n'y a pas de
langage dans maxicom : écrivez le script en shell, en Python ou dans tout ce qui
ouvre un socket.

L'API est désactivée par défaut. Activez-la avec `enabled = true` dans la
section `[api]` de `config.toml`. Un script qui envoie à l'appareil a aussi
besoin de `device = "on"`, ou de `ask` pour que vous acceptiez chaque commande.
Voir [Permissions](api.md#permissions).

## Pourquoi pas de langage dans maxicom {#why-no-language-inside-maxicom}

maxicom ne lance jamais un autre programme, et n'exécute pas non plus de
fichiers de script. Le script est un programme à vous qui parle à maxicom :

- vous l'écrivez dans le langage que vous utilisez déjà, avec ses boucles, ses
  bibliothèques et son débogueur ;
- il tourne où vous voulez : à côté de maxicom, ou sur un autre ordinateur en
  SSH ;
- ce qu'il a le droit de faire est réglé dans `[api]`, et vous voyez chacune de
  ses actions à l'écran, où votre propre `cancel` l'arrête.

Pour ce qui n'a besoin que d'une touche, mettez-y une [ligne de
commande](command-line.md) : `dtr off; rts on; sleep 100; rts off` redémarre une
carte d'un seul appui. Pour un prompt auquel répondre chaque fois qu'il
apparaît, utilisez un [trigger](triggers.md).

## Attendre l'appareil : `wait-for` {#waiting-for-the-device-wait-for}

Une ligne de commande sait déjà attendre. `wait-for` retient le reste de la
ligne jusqu'à l'arrivée d'un de ses textes :

```text
send "flash\r"; wait-for-ms 30000 OK ERROR; send "reset\r"
```

Elle n'accepte que des textes, pas de motifs, et abandonne le reste de la ligne
si aucun n'arrive à temps. Pour plus que cela, écrivez un script. Voir [Attendre
l'appareil](command-line.md#waiting-for-the-device-wait-for).

## Depuis le shell {#from-the-shell}

`maxicom cli` lance une ligne de commande dans le maxicom en cours, et attend sa
fin. Un script shell les enchaîne :

```sh
#!/bin/sh
# redémarrer la carte, attendre son prompt de login, se connecter
maxicom cli 'board-reset; wait-for-ms 30000 "login:"' || exit 1
maxicom cli 'send "root\r"; wait-for "Password:" "# "'
```

Le code de sortie dit comment chaque appel s'est passé : 0 quand la ligne de
commande est allée au bout, d'autres quand elle a été refusée, annulée ou a
dépassé son temps, par exemple si `login:` n'est pas arrivé.
`maxicom cli rx --since OFFSET` écrit les octets reçus à partir d'une position,
et dit sur stderr à quelle position reprendre au prochain appel. Voir [Depuis le
shell](api.md#from-the-shell-maxicom-cli) pour toutes les options.

## Le client Python {#the-python-client}

Pour un script qui lit ce qui arrive et décide, il y a un client Python dans le
dépôt de maxicom : `examples/python/maxicom.py`. C'est un seul fichier, qui
n'utilise que la bibliothèque standard de Python, pour Linux, macOS et Windows.
Copiez-le à côté de votre script, ou mettez son dossier dans `PYTHONPATH`.

```python
import maxicom

with maxicom.Client.connect() as client:
    client.call("hello", {"client": "version-check"})
    client.watch()
    client.send(b"version\r")
    found = client.expect(rb"v(\d+)\.(\d+)", timeout=5)
    print("version", found.group(1).decode(), found.group(2).decode())
```

`Client.connect()` atteint le seul maxicom en cours ; donnez-lui `pid=` ou
`socket=` s'il y en a plusieurs. Le nom donné à `hello` est celui que montre le
[popup de question](popups.md#questions).

### Envoyer et lancer des commandes {#sending-and-running-commands}

| Méthode | Effet |
| --- | --- |
| `send(data)` | Envoie des octets à l'appareil, exactement comme donnés |
| `run(line)` | Lance une ligne de commande et attend sa fin : ses messages et les valeurs de ses getters |
| `query(getter)` | Donne la valeur d'un getter : `query("status")`, `query("get local-echo")` |
| `notify(level, text)` | Vous montre une notification dans maxicom : `info`, `success`, `warn` ou `error` |
| `call(method, params)` | Envoie n'importe quelle requête de l'API et donne son résultat |

`run` prend une ligne de commande comme vous la taperiez. Pour y mettre un texte
quelconque comme un seul mot, protégez-le avec `maxicom.quote(text)`. Une
commande refusée lève `maxicom.RpcError`, avec le `code` d'erreur de l'API.

### Attendre l'appareil : `expect` {#waiting-for-the-device-expect}

`expect(pattern, timeout)` attend une regex dans les octets reçus et donne le
résultat. Il lit les octets à partir du moment où vous avez appelé `watch()` :
appelez-le donc avant ce qui fait répondre l'appareil :

```python
client.watch()
client.run("board-reset")
client.expect(r"=> ", timeout=30)        # le prompt, après le log de boot
client.send(b"printenv\r")
found = client.expect(r"=> ")
print(found.string[: found.start()].decode())   # ce qui est arrivé avant le prompt
```

La recherche se fait sur des octets. Un motif en texte est encodé en UTF-8, et
ses groupes reviennent en octets. Ce qui est arrivé après le résultat reste pour
le prochain `expect`, et `pending()` donne ce qui reste. Si rien ne correspond à
temps, il lève `TimeoutError`.

### Suivre ce qui arrive {#following-what-comes-in}

Ces méthodes bouclent sur ce qui arrive, au fur et à mesure. Chacune s'abonne au
moment de l'appel : rien de ce qui arrive ensuite n'est donc perdu, même avant
que la boucle commence à lire.

| Méthode | Donne |
| --- | --- |
| `rx(since=None)` | Les octets reçus, par morceaux : à partir de la position `since`, ou de maintenant |
| `lines(since=None)` | Les lignes reçues en texte, sans leur `\r\n` |
| `events(kinds=None)` | Les [événements](protocol.md#events), des types donnés ou tous |

```python
for event in client.events(["link-lost", "link-opened"]):
    print(event["time"], event["kind"])
```

La boucle se termine quand maxicom quitte. Chacune accepte aussi un `timeout` :
sans rien de nouveau pendant ce nombre de secondes, elle lève `TimeoutError`.

## Les démos {#the-demos}

Trois scripts à côté du client le montrent en action. L'option `--help` de
chacun liste ses options.

| Script | Effet |
| --- | --- |
| `boot_test.py` | Redémarre la carte, attend son prompt, envoie une commande de test et lit `PASS` ou `FAIL`, pour la CI |
| `log_watch.py` | Compte les lignes de log par niveau et par étiquette, et vous montre une notification à chaque crash |
| `uboot.py` | Arrête l'autoboot de U-Boot, règle ses variables, les enregistre et démarre |

```sh
./boot_test.py --reset board-reset --prompt '=> $' 'run selftest'
./log_watch.py --levels E,W --crash 'panic|watchdog'
./uboot.py --reset board-reset --save bootdelay=3 ipaddr=192.168.1.50
```

`boot_test.py` affiche une ligne, `PASS`, `FAIL` ou `TIMEOUT`, et son code de
sortie dit la même chose à un job de CI :

| Code de sortie | Signification |
| --- | --- |
| 0 | Réussi |
| 1 | Échoué |
| 2 | Mauvaises options |
| 3 | Temps dépassé : pas de prompt, ou pas de résultat |
| 4 | Aucun maxicom n'a répondu, ou il a refusé une commande |

`uboot.py` utilise les mêmes codes, 1 quand U-Boot a refusé une commande.
`log_watch.py` tourne jusqu'à Ctrl-C ou jusqu'à ce que maxicom quitte, puis
affiche les comptes.

## Depuis un autre ordinateur {#from-another-computer}

Toutes les démos ont les mêmes options pour choisir leur maxicom :

| Option | Atteint |
| --- | --- |
| `--pid PID` | Le maxicom qui a cet identifiant de processus |
| `--socket PATH` | Le maxicom qui écoute à ce chemin, `$MAXICOM_SOCKET` par défaut |
| `--via COMMAND` | Le maxicom d'un autre ordinateur, à travers une commande : `--via 'ssh bench maxicom api'` |

Avec `--via`, le script lance la commande et parle par ses stdin et stdout :
maxicom, lui, ne lance toujours rien. Dans vos propres scripts,
`maxicom.add_arguments(parser)` ajoute ces options à un parser argparse, et
`maxicom.from_arguments(args, name)` donne le client choisi.
`Client.command(["ssh", "bench", "maxicom", "api"])` fait la même chose que
`--via` sans les options. Voir [Depuis un autre
ordinateur](api.md#from-another-computer).

Un banc de test où personne n'est assis peut faire tourner maxicom sans écran,
seulement pour les scripts : voir [Headless](headless.md).
