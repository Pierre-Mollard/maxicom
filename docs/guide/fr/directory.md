# Le répertoire {#the-directory}

Le répertoire liste tout ce que vous pouvez ouvrir : vos liens enregistrés, les
ports série que le système voit, les ports virtuels créés par des programmes
comme socat ou QEMU, et les ponts TCP vers un port série qui tournent sur cette
machine. Ouvrez-le avec `Ctrl-a d`, la commande `directory`, ou Directory dans
le menu du clic droit.

![Le répertoire sur l'onglet Saved links, après un test : in use, free, reachable, refused, not found ; la longue adresse de la ligne sélectionnée est coupée au milieu, et en entier sous le tableau](../images/directory.png)

## Les onglets {#the-tabs}

| Onglet | Colonnes |
| --- | --- |
| Saved links | Name, Address, Line (les réglages de ligne), State |
| Serial ports | Port (son chemin), Alias, Device, ID, State |
| Virtual ports | Name, Port, Program, State |
| TCP bridges | Address, Serves, Program, State |

Le nom d'un lien enregistré s'affiche dans [sa
couleur](saved-links.md#its-color).

Changez d'onglet avec Tab et Shift-Tab, Left / Right, ou un clic sur l'onglet.

Le répertoire s'ouvre sur Saved links si vous en avez au moins un, avec le lien
en cours sélectionné. Sinon, il s'ouvre sur Serial ports ou, quand aucun port
série n'est listé, sur Virtual ports ou TCP bridges s'ils ont quelque chose. `●`
indique le lien en cours.

Sous Linux, Device donne le fabricant et le produit d'un port USB
(`Silicon Labs CP2102 USB to UART Bridge Controller`), et ID son `vid:pid`
(`10c4:ea60`), tous deux lus dans sysfs. Ils restent vides pour les UART de la
carte mère et sur les autres systèmes.

La colonne State affiche `in use`, `opening…`, ou le résultat d'un
[test](#testing-the-ports-and-links).

Une colonne vide sur toutes les lignes est cachée. Sur un écran étroit, la
colonne de l'adresse ou de l'appareil est raccourcie.

Un nom, une adresse, un appareil ou un état trop long est coupé au milieu : on
voit ainsi son début et sa fin. La fin d'un chemin `by-id` ou d'un nom
d'appareil contient souvent le numéro de série, ou la partie qui distingue deux
cartes.

```text
board-with-a-v…ame-for-testing  /dev/serial/by…85BI-if00-port0
```

Les cellules raccourcies de la ligne sélectionnée sont écrites en entier sous le
tableau, une par ligne, après le nom de leur colonne.

## Alias {#aliases}

Sous Linux, udev donne à un port USB d'autres noms, qui ne changent pas quand
vous le rebranchez. La colonne Alias les montre sur la ligne du port : le
premier par son nom de fichier, puis le nombre des autres (`myboard +1`) :

1. un nom donné par votre propre règle udev, dans `/dev` (`/dev/myboard`) ;
2. `/dev/serial/by-id/...`, d'après la carte et son numéro de série ;
3. `/dev/serial/by-path/...`, d'après la prise USB où elle est branchée.

`s` enregistre un port sous son premier alias. Le lien enregistré retrouve donc
la carte après un rebranchement, quand `ttyUSB0` est peut-être devenu `ttyUSB1`.
Un lien ouvert par un alias marque bien son port comme en cours.

## Ports virtuels {#virtual-ports}

Des programmes comme socat, QEMU (`-serial pty`) ou Renode créent un pty qui se
comporte comme un port série. L'onglet Virtual ports les liste, sous Linux :

```bash
socat -d -d pty,raw,echo=0,link=/tmp/board exec:'zsh -l',pty,stderr,setsid,ctty,sane
```

```text
  Name         Port        Program
  /tmp/board   /dev/pts/8  socat (184849)
```

Un pty est listé quand un programme tient son autre bout et qu'aucun processus
ne l'utilise comme terminal : vos shells, vos panneaux tmux et vos sessions ssh
ne sont jamais listés. Son nom est un lien vers lui, placé directement dans
`/tmp` ou `$XDG_RUNTIME_DIR`, comme le `link=` de socat ; sans lien, la ligne
montre le pty (`/dev/pts/12`). Enter et `s` utilisent ce nom : un lien
enregistré et les sessions le gardent donc.

Seuls vos propres programmes peuvent être lus. Sur un kernel trop ancien pour
dire quel pty un programme tient, l'onglet reste vide.

## Ponts TCP {#tcp-bridges}

Un programme qui sert un port série en TCP sur cette machine apparaît dans
l'onglet TCP bridges, sous Linux, avec ce qu'il sert quand sa ligne de commande
le dit :

| Programme | Listé quand | S'ouvre en |
| --- | --- | --- |
| ser2net | toujours | `tcp://` |
| socat | `tcp-listen:<port>` avec un appareil ou un pty de l'autre côté | `tcp://` |
| QEMU | `-serial tcp:...` ou `telnet:...`, ou un `-chardev socket` sur ce port (mais ni `-gdb` ni `-monitor`) | `tcp://` ou `telnet://` |
| Un serveur RFC 2217 | `rfc2217_server.py` de pyserial, `esp_rfc2217_server` d'esptool | `rfc2217://` |

Les autres programmes qui écoutent, une base de données ou un serveur de
développement, ne sont pas listés. Un pont qui écoute sur toutes les adresses ou
sur le loopback s'ouvre sur `localhost`.

L'état d'un pont est `listening`, tel qu'il a été trouvé. Le test ne s'y
connecte jamais, ni à un lien enregistré qui pointe vers lui : sans `fork`,
socat sert un seul client et se termine avec lui, donc un test arrêterait le
pont.

Les ponts sur d'autres machines ne peuvent pas être trouvés : c'est à vous de
donner leur adresse, voir [Liens TCP](tcp-links.md).

## Ouvrir un lien {#opening-a-link}

Sélectionnez une ligne et appuyez sur Enter :

- un lien enregistré s'ouvre avec ses propres réglages de ligne ;
- un port série, un port virtuel ou un pont TCP s'ouvre comme avec la commande
  `open`, un port avec les réglages de ligne en cours.

Le répertoire reste ouvert, avec `opening…` sur la ligne, jusqu'à ce que le lien
soit ouvert. En cas d'échec, la ligne dit pourquoi, et le lien que vous
utilisiez revient avec ses réglages de ligne.

## Touches {#keys}

En plus des [touches des popups](popups.md) :

| Onglet | Touche | Effet |
| --- | --- | --- |
| Saved links | `n` | Créer un lien enregistré |
| Saved links | `e` | Modifier le lien sélectionné |
| Saved links | `s` | Enregistrer le lien en cours |
| Saved links | `x`, `Del` | Supprimer le lien sélectionné, après une question |
| Serial ports, Virtual ports, TCP bridges | `s` | Enregistrer la ligne sélectionnée comme lien, un port par son premier alias |
| Serial ports, Virtual ports, TCP bridges | `r` | Refaire la liste (les ports USB vont et viennent) |
| Tous | `t` | Tester les ports et les liens enregistrés |
| Tous | `J` | Ouvrir la [liste des sessions](capture.md#session-browser) |

`J Sessions`, au bout de la ligne des onglets, l'ouvre aussi avec un clic. `j`
descend dans la liste, comme dans tous les popups.

`n`, `e` et `s` ouvrent le formulaire d'un lien enregistré, voir [Liens
enregistrés](saved-links.md#editing-in-the-app).

## Tester les ports et les liens {#testing-the-ports-and-links}

`t` teste tous les liens enregistrés, tous les ports série et tous les ports
virtuels, et écrit le résultat dans la colonne State. Chaque adresse est testée
une fois : un lien enregistré sur un port listé partage le résultat du port. Le
lien en cours n'est pas testé, ni les [ponts TCP](#tcp-bridges) trouvés ici.

Un test sans réponse au bout de 2 secondes affiche `no answer`.

### Ports série {#serial-ports}

| Résultat | Signification |
| --- | --- |
| `free` | Rien ne tient le port |
| `busy` | Un autre programme le tient, nommé s'il est connu : `busy: picocom (1234)`, `busy: maxicom 4242 (pierre)` |
| `in use` | Ce maxicom l'a ouvert, sous un autre nom du même appareil |
| `no access: join dialout` | Il vous manque la permission ; le groupe cité est celui qui possède le port |
| `not found` | Le port a disparu (débranché) |
| `no lock` | Sous macOS seulement : aucun verrou ne le tient (voir plus bas) |

### Liens TCP {#tcp-links}

| Résultat | Signification |
| --- | --- |
| `reachable` | La connexion a été acceptée |
| `refused` | Rien n'écoute sur ce port |
| `unreachable` | La machine est injoignable |
| `unknown host` | Le nom n'est pas résolu |

Le test se connecte une fois et ferme aussitôt. Gardez en tête que l'appareil
voit une connexion, et qu'un pont qui n'accepte qu'un client peut lâcher celui
qu'il a.

### Comment un port est testé {#how-a-port-is-tested}

Ouvrir un port active DTR et RTS, ce qui redémarre les cartes avec un circuit
d'auto-reset (ESP32, Arduino). Sous Linux et macOS, le test n'ouvre donc jamais
un port. Il regarde, dans l'ordre :

1. les [verrous](locks.md) de maxicom ;
2. les fichiers de verrou UUCP que minicom et lockdev écrivent, avec aussi la
   façon dont minicom les nomme (`LCK..pts_3`) ;
3. `/proc/locks`, pour le `flock` pris par picocom, tio, pyserial et maxicom ;
4. les fichiers ouverts des processus dans `/proc`, pour vos propres processus
   seulement ;
5. les permissions du port.

Les trois premiers montrent les programmes de tous les utilisateurs. Un port
tenu sans verrou par le programme d'un autre utilisateur (screen, cu) n'est pas
visible sans root, et s'affiche `free`.

macOS n'a pas de `/proc` : un port qu'aucun verrou ne tient affiche donc
`no lock` au lieu de `free`.

Sous Windows, il faut ouvrir le port pour savoir s'il est libre. Le test l'ouvre
sans changer ses réglages, ce qui peut redémarrer une carte. Un port tenu par un
autre maxicom est trouvé par son verrou, sans l'ouvrir.

## Pour un script {#for-a-script}

Dans la ligne d'un trigger ou d'un profil, ou pour un programme à travers
l'[API](api.md), `directory` n'ouvre rien et donne le contenu des onglets :

- `links`, les liens enregistrés de cette machine, chacun avec son `name`, son
  `address`, son `kind`, son `baud` et son `framing` quand il en a, et son
  `state` ;
- `ports`, les ports série, chacun avec son `port`, ses `aliases`, son `device`
  et son `id` USB s'ils sont connus, et son `state` ;
- `virtual`, les ports virtuels, chacun avec son `address` (son lien, sinon son
  pty), son `pty`, son `program` et son `state` ;
- `bridges`, les ponts TCP, chacun avec son `address`, ce qu'il sert (`serves`)
  si c'est connu, son `program`, et l'état `listening`.

Si `links.toml` ne s'est pas chargé, `links_error` dit pourquoi à la place de
`links`.

Les ports série et virtuels sont testés comme plus haut. Les liens TCP ne le
sont pas : leur test attend une réponse, donc leur `state` est `unprobed`. Un
état est un seul mot : `free`, `in-use`, `busy`, `no-access`, `missing`,
`no-lock` ou `error`, avec un `detail` pour dire qui tient le port, quel groupe
rejoindre, ou l'erreur.
