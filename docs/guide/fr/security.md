# Sécurité et données {#security-and-data}

Ce que maxicom fait sur votre ordinateur : à quoi il se connecte, ce qu'il lit
et écrit, et ce qu'il laisse faire à l'appareil et aux autres programmes. Pour
signaler une faille, voir
[SECURITY.md](https://github.com/Pierre-Mollard/maxicom/blob/main/SECURITY.md).

## En bref {#in-short}

- Pas de télémétrie, pas de recherche de mise à jour, pas de compte. maxicom
  marche de la même façon hors ligne.
- Il ne se connecte qu'aux liens TCP que vous ouvrez, et à vos liens TCP
  enregistrés quand vous les testez dans le répertoire. Il n'écoute jamais sur
  un port réseau.
- Il ne lance jamais un autre programme.
- Il n'envoie à l'appareil que ce que vous, votre configuration ou un programme
  que vous avez autorisé demandez, plus les réponses aux requêtes de terminal,
  que vous pouvez désactiver.
- D'autres programmes peuvent le piloter avec une API locale, désactivée par
  défaut. Une fois activée, seul votre propre utilisateur y accède, et toucher
  l'appareil par elle reste interdit jusqu'à ce que vous l'autorisiez.
- Il tourne avec votre utilisateur : ni root, ni service, ni driver.

## Réseau {#network}

maxicom n'a ni client HTTP ni TLS dans son code ou ses dépendances. Ses seules
connexions sont en TCP :

| Quand | Se connecte à |
| --- | --- |
| Vous ouvrez un [lien](tcp-links.md) `tcp://`, `telnet://` ou `rfc2217://` | L'adresse que vous avez donnée, à nouveau toutes les 500 ms tant qu'elle ne répond pas |
| `t` dans le [répertoire](directory.md#testing-the-ports-and-links) | Chaque lien TCP enregistré une fois : connexion, puis fermeture aussitôt |

Un nom de machine demande une recherche DNS, faite par le système. C'est tout le
trafic de maxicom : rien au démarrage, rien en arrière-plan. Il ne se connecte
jamais aux ponts TCP que le répertoire trouve sur cette machine.

Un lien TCP transporte les octets de l'appareil tels quels : sans identification
ni chiffrement. Pour atteindre un pont à travers un réseau qui n'est pas sûr,
passez par votre propre `ssh -L`, voir [À travers un tunnel
SSH](tcp-links.md#through-an-ssh-tunnel).

L'[API](api.md) n'est pas un port réseau, voir [Les programmes qui pilotent
maxicom](#programs-that-drive-maxicom).

## Programmes {#programs}

maxicom ne lance jamais un autre programme : ni shell, ni navigateur, ni outil
de presse-papiers, ni éditeur.

- Un lien dans la sortie de l'appareil est copié, jamais ouvert, voir
  [Liens](terminal-mode.md#links).
- Une copie va dans votre presse-papiers à travers votre terminal, comme une
  séquence d'échappement (OSC 52), voir [Le presse-papiers passe par votre
  terminal](limits.md#the-clipboard-goes-through-your-terminal).
- Les [commandes nommées](keybindings.md#named-commands), les
  [triggers](triggers.md) et les [profils](profiles.md) lancent les commandes de
  maxicom, jamais des commandes shell.
- maxicom n'a pas SSH. Un programme sur un autre ordinateur l'atteint avec un
  `ssh` que vous lancez, voir [Depuis un autre
  ordinateur](api.md#from-another-computer).

## Ce qu'il écrit {#what-it-writes}

| Quoi | Où | Contient | Supprimé |
| --- | --- | --- | --- |
| Les fichiers de configuration | Le dossier de configuration, voir [Où sont ses fichiers](install.md#where-its-files-are) | Vos réglages, touches, thème, triggers, courbes, surlignages, profils, et les liens enregistrés : leurs noms, ports ou adresses, et réglages de ligne | Quand vous les supprimez ; `--reset-config` garde un `.bak` |
| Les sauvegardes de session | Le dossier des sessions, dans le dossier de cache | Tout ce que l'appareil a envoyé, quand, vos commentaires et les notifications. En mode ligne, le `.log` contient aussi les lignes que vous avez envoyées (`record_tx`) | Les plus anciennes d'abord, au-delà de 5 Gio en tout par défaut, voir [Nettoyer les vieilles sessions](capture.md#cleaning-up-old-sessions) |
| Les enregistrements, captures d'écran, fichiers téléchargés | Les dossiers que vous choisissez | Ce que vous avez demandé | Jamais par maxicom |
| Les fichiers de verrou | Un dossier partagé par tous les utilisateurs, voir [Verrous des ports](locks.md) | Le PID de maxicom, votre nom d'utilisateur, la machine, l'adresse du lien, l'heure de début | À la fermeture du lien |
| Le socket de l'API, quand elle est activée | Votre propre dossier d'exécution (Unix) | Rien : d'autres programmes s'y connectent | Quand maxicom s'arrête, ou au démarrage suivant après un crash |

Une sauvegarde de session peut contenir ce que vous préféreriez ne pas garder :
tout ce que l'appareil a affiché et, en mode ligne, ce que vous avez tapé, mot
de passe compris. Le dossier des sessions n'est donc qu'à vous : sous Linux et
macOS, maxicom le crée en mode 700, et l'y ramène s'il le trouve plus ouvert, ce
qui protège aussi les sessions déjà dedans. Sous Windows, le dossier est dans
votre propre `AppData`, déjà fermé aux autres utilisateurs. Les enregistrements,
les captures d'écran et les fichiers de configuration sont écrits avec vos
permissions habituelles, comme vos autres fichiers.

Pour garder moins, ou rien :

- `enabled = false` dans `[sessions]` arrête la sauvegarde de session (lu au
  démarrage) ;
- `max_size` et `keep` dans `[sessions]` limitent ce qui est gardé, voir
  [Réglages de capture](capture.md#settings) ;
- `D` dans la [liste des sessions](capture.md#keys) supprime toutes les sessions
  sauf celles en cours ;
- pour enlever tout ce que maxicom a écrit, supprimez son dossier de
  configuration et son dossier de cache (`maxicom --cache-dir` affiche le
  dossier des sessions). Les fichiers de verrou et le socket disparaissent tout
  seuls.

## Ce qu'il lit {#what-it-reads}

maxicom lit ses propres dossiers de configuration et de cache, et les fichiers
que vous nommez. Pour lister les ports, trouver qui en tient un et trouver les
autres maxicom, il lit les dossiers système ci-dessous, chacun seulement quand
c'est nécessaire. Il lit des noms, des liens et de petits fichiers d'état ; il
n'ouvre aucun périphérique pour cela, sauf pour le test sous Windows.

### Linux {#linux}

| Dossier | Lu pour | Quand |
| --- | --- | --- |
| `/sys/class/tty`, `/dev` | Les ports série, et le fabricant, le modèle et le numéro de série de chaque port USB | Le répertoire et la liste des ports |
| `/dev`, `/dev/serial/by-id`, `/dev/serial/by-path` | Les autres noms de chaque port (liens udev) | Le répertoire |
| `/tmp`, `$XDG_RUNTIME_DIR` | Les liens vers des ports virtuels (le `link=` de socat), pas leurs sous-dossiers | Le répertoire |
| `/proc/<pid>/fd`, `/proc/<pid>/fdinfo`, `/proc/<pid>/comm` | Quel programme tient un port ou un port virtuel | Le répertoire, son test, l'ouverture d'un port |
| `/proc/net/tcp`, `/proc/net/tcp6`, `/proc/<pid>/cmdline` | Les ponts TCP qui écoutent sur cette machine, et ce qu'ils servent | Le répertoire |
| `/proc/locks` | Qui tient un `flock` sur un port | Son test, l'ouverture d'un port |
| `/etc/locks`, `/var/lock`, `/run/lock`, `/usr/spool/locks`, `/var/spool/locks`, `/var/spool/lock`, `/usr/spool/uucp`, `/var/spool/uucp`, et le `lockdev/` de chacun | Les fichiers de verrou UUCP des autres programmes | Son test, l'ouverture d'un port |
| `/run/lock/maxicom` ou `/tmp/maxicom-locks` | Les liens tenus par d'autres maxicom | Le répertoire, l'ouverture d'un lien |
| `$XDG_RUNTIME_DIR/maxicom`, sinon `/tmp/maxicom-<uid>` | Les autres maxicom de votre utilisateur, pour `maxicom cli` et MCP | Un client qui cherche maxicom ; le démarrage de maxicom avec l'API activée |

`/proc` ne montre que ce que le système laisse voir à votre utilisateur : les
fichiers ouverts de vos propres processus, les sockets en écoute de tout le
monde.

### macOS {#macos}

| Dossier | Lu pour | Quand |
| --- | --- | --- |
| `/dev` | Les ports série (`cu.*`, `tty.*`) et leurs autres noms | Le répertoire et la liste des ports |
| Les dossiers de verrous UUCP, comme sous Linux | Les fichiers de verrou des autres programmes | Son test, l'ouverture d'un port |
| `/tmp/maxicom-locks` | Les liens tenus par d'autres maxicom | Le répertoire, l'ouverture d'un lien |
| `$TMPDIR/maxicom-<uid>` | Les autres maxicom de votre utilisateur | Un client qui cherche maxicom ; le démarrage de maxicom avec l'API activée |

### Windows {#windows}

| Endroit | Lu pour | Quand |
| --- | --- | --- |
| La clé de registre `HKLM\HARDWARE\DEVICEMAP\SERIALCOMM` | Les ports série | Le répertoire et la liste des ports |
| `%ProgramData%\maxicom\locks` | Les liens tenus par d'autres maxicom | Le répertoire, l'ouverture d'un lien |
| La liste des pipes `\\.\pipe\` | Les autres maxicom | Un client qui cherche maxicom |

Sous Windows, le test du répertoire ouvre chaque port série pour savoir s'il est
libre, voir [Comment un port est testé](directory.md#how-a-port-is-tested).

Sur la ligne de commande, Tab liste le dossier dont vous tapez le chemin.

## Ce que l'appareil peut faire {#what-the-device-can-do}

Les octets de l'appareil ne sont pas dignes de confiance : une carte peut faire
tourner n'importe quoi, ou afficher un binaire par erreur. maxicom les montre à
travers son propre émulateur de terminal. Ils n'atteignent jamais votre terminal
tels quels : un appareil ne peut donc pas changer de lui-même les réglages, le
titre ou le presse-papiers de votre terminal.

| L'appareil peut | Par défaut |
| --- | --- |
| Obtenir des réponses aux requêtes de terminal : la position du curseur, l'identité et la taille du terminal, ses modes, le focus | Oui, voir [Répondre aux requêtes de l'appareil](terminal-mode.md#answering-the-devices-queries). Seulement pour les données en direct en mode terminal ; `answer_groups = []` les désactive |
| Lire le titre de votre fenêtre ou votre presse-papiers | Jamais, voir [Jamais de réponse](terminal-mode.md#never-answered) |
| Copier dans votre presse-papiers (OSC 52) | Non : `device_clipboard` dans `[terminal_mode]` |
| Montrer un titre dans le cadre de l'historique | Oui : `show_device_title` dans `[ui]` |
| Montrer un lien | Affiché souligné, copié seulement quand vous cliquez dessus |
| Obtenir un answerback sur ENQ | Non : `enq_answer` est vide |
| Envoyer un fichier | Seulement après que vous avez lancé un [download](file-transfers.md#downloading). Le nom qu'il donne est réduit à un simple nom de fichier dans votre dossier de téléchargement (un nom de périphérique Windows comme `NUL` ou `COM1` devient `received.bin`), et un fichier existant n'est jamais remplacé |

Un appareil qui fait planter ou bloque maxicom, ou qui contourne le tableau
ci-dessus, est une faille : merci de la
[signaler](https://github.com/Pierre-Mollard/maxicom/blob/main/SECURITY.md).

## Ce qui peut envoyer à l'appareil {#what-can-send-to-the-device}

Rien n'atteint l'appareil sans venir d'une de ces sources :

| Qui | Quoi | À vous de régler |
| --- | --- | --- |
| Vous | Ce que vous tapez, collez, ou envoyez avec une commande, un upload de fichier | — |
| Le terminal | Les réponses à ses requêtes, ci-dessus | `answer_groups` |
| L'ouverture d'un lien | DTR et RTS, qui peuvent redémarrer une carte | `dtr` et `rts`, voir [DTR et RTS à l'ouverture](links.md#dtr-and-rts-on-open) |
| Les [triggers](triggers.md) | Ce que dit leur règle, quand leur texte arrive | `triggers.toml`, et `trigger add` |
| Les [profils](profiles.md) | Leurs lignes `on_load` quand un lien s'ouvre | Les profils que vous donnez à un lien ; aucun n'en a par défaut |
| Les [commandes nommées](keybindings.md#named-commands) | Leur ligne de commande, sur leur touche | `keymap.toml` |
| Les [programmes et agents](api.md) | Ce qu'ils envoient | Le niveau `device` de `[api]`, à off par défaut |

maxicom ne tape jamais une commande de lui-même : un trigger, un profil ou un
programme n'envoie que ce que vous avez écrit ou autorisé.

## Les programmes qui pilotent maxicom {#programs-that-drive-maxicom}

L'[API](api.md) et le [serveur MCP](mcp.md) permettent à des scripts et à des
agents IA d'utiliser maxicom. L'API est désactivée par défaut : `enabled = true`
dans `[api]`, ou `--headless`, l'active, voir [L'activer](api.md#turning-it-on).

- **Qui peut se connecter :** seulement votre propre utilisateur. Sous Unix,
  l'API est un socket dans un dossier où vous seul pouvez entrer (mode 700,
  refusé s'il appartient à un autre utilisateur ou qu'un autre peut y écrire),
  le socket lui-même étant en mode 600. Sous Windows, c'est un named pipe dont
  la sécurité n'autorise que vous, et les clients de maxicom (`maxicom cli`,
  `maxicom mcp`) vérifient que le pipe qu'ils atteignent est servi par un
  processus de votre compte. Un autre utilisateur ne peut pas se faire passer
  pour votre maxicom. Il n'y a pas de port réseau : depuis un autre ordinateur,
  un programme passe par votre `ssh`.
- **Ce qu'ils peuvent faire :** trois niveaux dans `[api]`. `read` (l'état) et
  `control` (maxicom lui-même : la vue, les marques, les réglages,
  l'enregistrement) sont activés ; `device` (envois, DTR et RTS, réglages de
  ligne, ouverture de liens, triggers, profils, transferts) est désactivé. `ask`
  vous montre d'abord chaque commande. Voir [Permissions](api.md#permissions).
- **Ce que vous voyez :** les programmes connectés s'affichent dans la barre
  d'état et dans le [popup des clients](api.md#the-clients-popup), où vous
  pouvez en déconnecter un.
- **Un agent IA** atteint maxicom avec `maxicom mcp`, un client de la même API :
  il a les mêmes niveaux que n'importe quel script, rien de plus.

## Ce qu'il lui faut {#what-it-needs}

- **Votre utilisateur, rien de plus :** ni root, ni setuid, ni service, ni
  driver.
- **Pour les ports série :** être dans le groupe du port, `dialout` sur Debian,
  Ubuntu, Fedora et RHEL, `uucp` sur Arch, voir
  [Permissions](install.md#permissions). Sur Fedora et RHEL, le groupe `lock`
  permet aussi à maxicom d'écrire un fichier de verrou UUCP ; il marche sans,
  voir [Verrous des ports](locks.md).
- **Sous Windows :** rien, sauf les droits d'administrateur pour
  l'[installeur](install.md#the-installer).

## Vérifier ce que vous installez {#checking-what-you-install}

Chaque release a des sommes de contrôle, des attestations de build et un SBOM,
et son `.rpm` est signé. Voir [Vérifier un
téléchargement](install.md#check-a-download).
