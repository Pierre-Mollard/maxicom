# Verrous des ports {#port-locks}

Tant qu'un lien est ouvert, maxicom tient des verrous (locks) que les programmes
de tous les utilisateurs peuvent voir. Cela évite que deux programmes partagent
un port par erreur, ce qui répartirait la sortie de l'appareil entre eux.

## Les verrous que maxicom prend {#the-locks-maxicom-takes}

### Sur un port série {#on-a-serial-port}

- **Un fichier de verrou UUCP**, `LCK..ttyUSB0`, qui contient le PID de maxicom,
  comme l'attendent les programmes qui utilisent ces fichiers. maxicom le crée
  avant d'ouvrir le port : deux programmes ne peuvent donc pas le prendre tous
  les deux. Il n'est écrit que là où le système laisse les utilisateurs le
  faire :

  | Système | Dossier |
  | --- | --- |
  | Debian, Ubuntu | `/run/lock` |
  | Fedora, RHEL, Rocky, Alma | `/run/lock/lockdev`, seulement pour les membres du groupe `lock` |
  | macOS | aucun |

- **Un `flock` sur l'appareil** (Linux, macOS). picocom, tio et pyserial
  prennent le même type de verrou.
- **Le mode exclusif** (Linux, macOS) : c'est le système qui refuse le port à
  tout autre programme qui essaie de l'ouvrir, quel que soit l'utilisateur, avec
  « Device or resource busy ». C'est ce qui écarte les autres programmes là où
  aucun fichier de verrou ne peut être écrit, comme sur Fedora et RHEL.

### Sur tous les liens {#on-any-link}

**Un verrou dans un dossier partagé par tous les utilisateurs**, avec à côté un
fichier `.info` qui donne le PID, l'utilisateur, la machine, l'adresse et
l'heure de début :

| Système | Dossier |
| --- | --- |
| Linux, macOS | `/run/lock/maxicom` là où le système laisse les utilisateurs le créer (Debian, Ubuntu), sinon `/tmp/maxicom-locks` |
| Windows | `%ProgramData%\maxicom\locks` |

C'est ainsi que les autres maxicom, et le test du [répertoire](directory.md),
savent qui tient un lien.

## Quand un port est déjà tenu {#when-a-port-is-already-held}

maxicom refuse d'ouvrir un port tenu par un autre programme, et le nomme :

```text
held by maxicom 4242 (pierre)
held by picocom (1234)
```

Le contrôle a lieu avant l'ouverture du port : la carte ne reçoit donc pas une
impulsion DTR (et un reset) pour rien.

Un port est considéré comme tenu quand :

- le programme d'un utilisateur, quel qu'il soit, a un verrou dessus ;
- sous Linux, un de vos programmes l'a ouvert, avec ou sans verrou.

Un pseudo-terminal (pty) n'est considéré comme tenu que par un verrou, car le
programme qui l'a créé (socat, par exemple) l'a toujours ouvert aussi.

Pour utiliser un port tenu par un autre maxicom, détachez-le là-bas avec
`Ctrl-a D`.

### Fichiers de verrou {#lock-files}

maxicom lit les fichiers de verrou dans tous les dossiers habituels :
`/var/lock`, `/run/lock`, `/var/spool/lock`, `/var/spool/uucp` et quelques
autres plus anciens, ainsi que le dossier `lockdev` de chacun, où Fedora et RHEL
gardent les leurs.

Un programme nomme son fichier de verrou d'après le chemin qu'on lui a donné,
qui peut être un alias de l'appareil. maxicom ramène chaque nom à l'appareil :
un port est donc tenu quel que soit le chemin utilisé par chaque programme :

| L'autre programme a ouvert | Son fichier de verrou | Trouvé |
| --- | --- | --- |
| `/dev/ttyUSB0` | `LCK..ttyUSB0` | oui |
| un lien dans `/dev` : `/dev/board`, `/dev/serial/by-id/usb-…` | `LCK..board`, `LCK..serial_by-id_usb-…` | oui |
| un chemin dans `/dev`, sur Fedora et RHEL | aussi `LK.000.188.000`, les numéros de l'appareil | oui, quel que soit son nom |
| `/dev/cu.usbserial-1` (macOS) | `LCK..cu.usbserial-1` | oui, aussi pour `/dev/tty.usbserial-1` |
| un lien hors de `/dev` : `~/board` (Debian, Ubuntu) | `LCK..board` | seulement si maxicom ouvre aussi un lien de ce nom |

### Ce qui ne se voit pas {#what-cant-be-seen}

Certains programmes ne laissent rien que maxicom puisse trouver :

- le programme d'un autre utilisateur qui tient le port sans aucun verrou ;
- un fichier de verrou nommé d'après un lien hors de `/dev`, comme dans la
  dernière ligne ci-dessus ;
- un fichier de verrou dont le PID appartient à un autre conteneur, ce qui ne
  veut rien dire en dehors.

Le mode exclusif écarte quand même tout programme lancé après maxicom, sauf ceux
lancés avec `sudo`, que le système laisse passer.

## Liens TCP {#tcp-links}

Un lien TCP déjà ouvert par un autre maxicom s'ouvre quand même, car certains
serveurs acceptent plusieurs clients. maxicom vous avertit et nomme l'autre. Le
verrou est le port du serveur : `tcp://`, `telnet://` et `rfc2217://` sur le
même `host:port` comptent pour un seul.

## Après un crash {#after-a-crash}

Un crash ne laisse rien qui bloque :

- le système libère le `flock` et le verrou du dossier partagé avec le
  processus ;
- un fichier de verrou UUCP dont le processus a disparu est périmé, et le
  programme suivant le remplace.

Un fichier de verrou sans PID, vide ou illisible, est différent : c'est
peut-être le verrou d'un autre programme, en cours d'écriture à cet instant.
maxicom n'en supprime jamais. Il refuse le port et donne le nom du fichier :

```text
held by a lock with no PID, /run/lock/LCK..ttyUSB0 (remove it if stale)
```

Si aucun programme n'utilise le port, supprimez ce fichier à la main.

À une fermeture normale, maxicom retire ses verrous lui-même.
