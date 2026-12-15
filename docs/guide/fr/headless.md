# Headless {#headless}

`maxicom --headless` lance maxicom sans écran ni clavier. Il ouvre le lien,
garde la sauvegarde de session, fait tourner les triggers et les profils comme
d'habitude, et il n'est piloté que par l'[API](api.md) : `maxicom cli`,
`maxicom api` ou un programme sur son socket.

C'est fait pour un banc de test où personne n'est assis : l'ordinateur où la
carte est branchée garde maxicom en marche, et vous l'atteignez depuis le vôtre
en SSH, comme l'explique [Depuis un autre
ordinateur](api.md#from-another-computer).

## Le lancer {#starting-it}

Donnez le lien comme d'habitude, puis mettez maxicom en arrière-plan avec le
shell, `nohup` ou un gestionnaire de services. maxicom ne se détache pas tout
seul :

```sh
maxicom --headless board &
nohup maxicom --headless /dev/ttyUSB0 > maxicom.log 2>&1 &
```

Un maxicom headless a besoin d'un appareil : sans lui, le
[répertoire](directory.md) attendrait un choix que personne ne fera, donc
maxicom s'arrête tout de suite avec le code 2. Un enregistrement marche aussi :
`maxicom --headless --replay boot.raw` le rejoue pour qu'un script de test le
lise avec l'API, toujours à l'identique.

Comme service utilisateur systemd, dans
`~/.config/systemd/user/maxicom.service` :

```ini
[Unit]
Description=maxicom on the board

[Service]
ExecStart=%h/.cargo/bin/maxicom --headless board
Restart=on-failure

[Install]
WantedBy=default.target
```

`systemctl --user enable --now maxicom` le démarre,
`journalctl --user -u maxicom` montre son log.

## L'API en headless {#the-api-in-headless}

L'API est la seule porte d'entrée : `--headless` l'active donc pour cette
exécution, même si `[api] enabled` vaut `false` dans `config.toml`, et le dit
dans le log. Si l'API ne peut pas démarrer (le dossier de son socket est
inutilisable, par exemple), rien ne pourrait atteindre maxicom : il dit pourquoi
et s'arrête avec le code 1.

Personne ne répond non plus au popup de l'API : un niveau à `ask` compte donc
comme `off`, ce que le log dit une fois. Les [permissions](api.md#permissions)
voulues vont dans le `config.toml` du banc, en général :

```toml
[api]
control = "on"
device = "on"   # off par défaut : envois, lignes de contrôle, ouverture d'un lien
```

## Le log {#the-log}

Ce que maxicom montre en notifications va ici sur stderr, une ligne chacune,
comme dans le fichier de notifications de la session : l'heure, le niveau, le
texte.

```text
maxicom: the API is on for this run, [api] enabled = false in the config
18:48:34 info    API listening on /run/user/1000/maxicom/maxicom-201795.sock
18:50:02 warn    Serial port lost
```

Les lignes qui commencent par `maxicom:` viennent du démarrage, avant
l'ouverture du lien : ce que headless a changé dans les réglages, ou pourquoi il
ne peut pas tourner. Rien ne va sur stdout. Un programme suit ce qui se passe
avec les [événements](protocol.md#events) de l'API plutôt qu'avec ce log.

## L'arrêter {#stopping-it}

`maxicom cli quit` l'arrête, depuis le banc ou en SSH. Avec un écran, `quit`
ouvre une question à laquelle vous seul répondez ; en headless personne ne le
pourrait, donc le `quit` d'un programme s'exécute tout de suite, si son niveau
`control` le permet. La CLI dit alors `maxicom quit` et s'arrête avec le code 6.

Un signal l'arrête de la même façon :

| Signal | Envoyé par |
| --- | --- |
| SIGTERM | `kill`, `systemctl stop` |
| SIGINT | Ctrl-C, quand maxicom tourne au premier plan |
| SIGHUP | La fermeture du terminal ou de la session SSH qui l'a lancé |

Chacun termine maxicom proprement, avec le code 0 : la sauvegarde de session
fermée, le [verrou](locks.md) du port libéré, le fichier du socket supprimé. Un
signal déjà ignoré au lancement de maxicom le reste : `nohup` ignore SIGHUP pour
que maxicom survive à la session SSH, et un script shell ignore SIGINT pour les
tâches qu'il lance avec `&`. Sous Windows, Ctrl-C, Ctrl-Break et la fermeture de
la fenêtre de console l'arrêtent.

## Les différences avec un maxicom à l'écran {#what-differs-from-a-maxicom-on-screen}

| | À l'écran | Headless |
| --- | --- | --- |
| Taille du terminal | Celle de la fenêtre | `[terminal_mode] rows` et `cols` (24 × 80 par défaut), lus au démarrage : un changement demande un redémarrage |
| `sessions.restore = "ask"` | Vous pose la question | Ne restaure jamais, et le log le dit |
| `quit` | Vous demande de confirmer | Quitte tout de suite |
| Copies vers le presse-papiers | À travers votre terminal (OSC 52) | Refusées, avec une erreur dans le log : il n'y a pas de terminal où copier |
| Notifications | Des boîtes à l'écran | Des lignes de log sur stderr |

Tout le reste marche comme à l'écran : les [triggers](triggers.md), les
[profils](profiles.md) et leurs hooks, la [capture](capture.md), la sauvegarde
de session et les [commandes](command-line.md) qu'un programme lance.
