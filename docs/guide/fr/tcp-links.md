# Liens TCP {#tcp-links}

Un lien TCP atteint l'UART de l'appareil à travers un pont : un programme ou un
boîtier qui copie les octets entre une connexion TCP et l'UART.

```bash
maxicom tcp://192.168.1.50:4000
maxicom telnet://192.168.1.50:2000
maxicom rfc2217://192.168.1.50:3335
```

## Choisir le schéma {#picking-the-scheme}

Le schéma, au début de l'adresse, dit ce que parle le pont. Prenez celui sur
lequel son serveur est réglé.

| Schéma | Parle | Réglages de ligne et lignes de contrôle |
| --- | --- | --- |
| `tcp://` | Les octets bruts, tels quels | Fixés par le pont |
| `telnet://` | Telnet : les octets de l'appareil, plus la négociation d'options du serveur | Fixés par le pont |
| `rfc2217://` | Telnet avec RFC 2217, qui laisse le client régler le port série du serveur | Fixés par maxicom, comme sur un port série |

Un serveur en mode telnet ouvert avec `tcp://` affiche quelques octets
illisibles à la connexion, comme `ÿû` : c'est sa négociation d'options. Utilisez
plutôt `telnet://` pour lui.

`--tcp 192.168.1.50:4000` sur la ligne de commande est identique à
`tcp://192.168.1.50:4000`.

## Ce qui peut en servir un {#what-can-serve-one}

| Pont | Schéma | Remarques |
| --- | --- | --- |
| Un pont TCP-UART dans le firmware de l'appareil | `tcp://` | ESP32 : ESP-Link, le stream server d'ESPHome, ou le vôtre. Pas de câble, ni de transfert USB depuis WSL2. |
| ser2net | Tous | Sur la machine où la carte est branchée : un accepter `tcp` pour `tcp://`, `telnet` pour `telnet://`, `telnet(rfc2217)` pour `rfc2217://`. |
| socat | `tcp://` | Partage un port sur le réseau, en brut. |
| `esp_rfc2217_server` d'esptool | `rfc2217://` | Partage le port d'un ESP32, avec les touches de reset et de bootloader. |
| `rfc2217_server.py` de pyserial | `rfc2217://` | Un petit serveur d'exemple, sur toute machine avec Python. |
| Un serveur de ports série | Tous | Moxa, Lantronix, Digi : mode TCP brut, telnet ou RFC 2217. |
| Un serveur de consoles | `telnet://` | Opengear, reverse telnet de Cisco. |
| Un émulateur | `tcp://` | QEMU avec `-serial tcp::4444,server,nowait`, Renode. |
| Les logs RTT d'une sonde de debug | `tcp://` | J-Link sur `localhost:19021`, `rtt server` d'OpenOCD. |

### Partager un port depuis une autre machine {#sharing-a-port-from-another-machine}

Sur la machine où la carte est branchée, le script du dépôt lance un pont brut :

```bash
./scripts/run_tcp.sh 4000 /dev/ttyUSB0 115200
```

Pour régler la ligne depuis maxicom, partagez plutôt le port en RFC 2217. Avec
ser2net, dans son fichier YAML :

```yaml
connection: &board
  accepter: telnet(rfc2217),tcp,3335
  connector: serialdev,/dev/ttyUSB0,115200n81,local
```

Avec esptool, pour un ESP32 sur une machine Windows, pendant que maxicom tourne
dans WSL2 sans transfert USB :

```bash
esp_rfc2217_server -p 4000 COM3
maxicom rfc2217://172.29.64.1:4000
```

Dans le mode NAT de WSL2, celui par défaut, l'adresse de Windows est celle de la
route par défaut de WSL, donnée par `ip route show default`, et elle change
après un redémarrage. Avec `networkingMode=mirrored` dans `.wslconfig`,
`localhost` marche à la place. Le pare-feu Windows doit laisser Python accepter
des connexions sur les réseaux publics.

Le serveur d'esptool redémarre la carte à chaque connexion ou déconnexion d'un
client, avant que maxicom n'envoie quoi que ce soit : détacher, rattacher ou
relancer maxicom la redémarre. Il joue aussi lui-même les séquences de reset et
de bootloader, dès le premier changement de DTR ou RTS des touches du profil, et
ne répond pas à ces changements.

### À travers un tunnel SSH {#through-an-ssh-tunnel}

maxicom n'a ni SSH ni TLS intégrés. Pour atteindre un pont sur une autre machine
par un lien chiffré, transférez son port avec `ssh -L`. L'authentification et le
chiffrement viennent de votre propre `ssh`, et cela marche pour les trois
schémas :

```bash
ssh -L 4000:localhost:3335 user@lab-pc
maxicom rfc2217://localhost:4000
```

Ou lancez maxicom sur cette machine, par SSH :

```bash
ssh -t user@lab-pc maxicom /dev/ttyUSB0
```

## Les différences avec un port série {#how-it-differs-from-a-serial-port}

### Telnet {#telnet}

Sur un lien `telnet://` ou `rfc2217://`, maxicom demande au serveur le mode
binaire dans les deux sens : les octets passent donc tels quels. Il refuse les
autres options telnet, comme l'écho, la taille de la fenêtre ou le type de
terminal : elles servent à un shell de login, et l'appareil est une console
série.

Les commandes telnet n'arrivent jamais à l'écran. Les enregistrements, le
fichier `.raw` de la session et le [panneau des octets bruts](raw-side-panel.md)
reçoivent tous les octets envoyés par l'appareil.

### Réglages de ligne sur un lien raw ou telnet {#line-settings-on-a-raw-or-telnet-link}

C'est le pont qui fixe le baud rate et le framing : maxicom n'a rien à régler.

- la barre d'état affiche `raw TCP` ou `telnet TCP` à leur place (la condition
  `line_settings` les cache) ;
- le popup des réglages de ligne ne montre que l'adresse ;
- `--baudrate`, `--bits`, `--parity`, `--stop-bits`, `--flow`, `--dtr` et
  `--rts` sont refusés ;
- `baud`, `framing`, `flow`, `dtr`, `rts` et `break` sont refusés.

### Réglages de ligne sur un lien RFC 2217 {#line-settings-on-an-rfc-2217-link}

Un lien `rfc2217://` marche comme un port série. La barre d'état montre son baud
rate et son framing, et le popup des [réglages de
ligne](links.md#line-settings), les options et les commandes marchent tous. Les
lignes de contrôle aussi : un [profil](profiles.md) qui redémarre la carte à
l'ouverture, ou avec une touche, le fait donc sur une carte distante.

maxicom envoie les réglages de ligne, puis [DTR et RTS à
l'ouverture](links.md#dtr-and-rts-on-open), dès que le serveur accepte RFC 2217.
Il les renvoie à chaque reconnexion.

maxicom n'attend pas les réponses du serveur : l'écran ne se fige donc jamais.
Si le serveur répond avec une autre valeur que celle demandée, un avertissement
le dit, comme `the server set 9600 baud, asked 115200 baud`.

Un serveur qui ne parle pas RFC 2217, comme un simple port telnet, le refuse à
la connexion. Un avertissement dit
`the server refuses RFC 2217: no line settings`. Les octets passent quand même,
mais les réglages de ligne et les lignes de contrôle sont refusés jusqu'à ce que
vous rouvriez le lien.

### Connexion et reconnexion {#connecting-and-reconnecting}

L'interface n'attend jamais le réseau. Pendant la connexion, elle affiche «
Connecting to … ».

Une machine éteinte, ou qui n'écoute pas encore, affiche « Connection Lost », et
maxicom réessaie toutes les 500 ms, comme pour un port débranché. Détacher et
rattacher marchent comme sur un port série.

Un lien qui meurt en silence, parce que l'appareil est éteint ou que le Wi-Fi a
coupé, est détecté par le keepalive TCP après 11 secondes environ, puis
réessayé.

### Temps {#timing}

Les touches tapées partent tout de suite. Les timestamps donnent l'heure
d'arrivée des octets depuis le réseau, pas celle de leur passage sur le fil du
côté de l'appareil.

Sur un lien RFC 2217, le réseau est présent entre chaque changement de DTR ou
RTS et le suivant. Sur un réseau local, cela ajoute peu à une séquence de reset
dont les étapes `sleep` durent 50 ms ou plus, comme celle du
[profil `esp32`](extras.md#esp32) ; un
lien lent ou lointain peut l'allonger.

### Sessions {#sessions}

Les sauvegardes de session sont gardées par adresse. Une session n'est restaurée
que sur la même adresse, et ses fichiers en portent le nom :
`192.168.1.50_4000`. Une session RFC 2217 garde aussi ses réglages de ligne,
comme une session série.

## Conseils {#tips}

Préférez une adresse IP à un nom en `.local` : les noms mDNS peuvent ne pas être
résolus dans WSL2.
