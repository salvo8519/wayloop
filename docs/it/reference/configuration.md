---
source: reference/configuration.md
source_hash: 45cb805c9e77
---
# Configurazione

Wayloop legge le sue impostazioni da cinque livelli. Un valore dato da un livello superiore
sostituisce l'intero valore di quella chiave nei livelli inferiori, liste comprese; le liste non
vengono mai unite. Dal più alto:

| Livello | Dove | Chi lo imposta |
| --- | --- | --- |
| Flag | `--set <section>.<key>=<value>` sulla riga di comando, una volta per chiave | Una persona, per una chiamata |
| Ambiente | Ogni variabile il cui nome inizia con `WAYLOOP_` | Una persona o un job |
| File utente | `config.toml` nella cartella della configurazione utente, solo chiavi personali | Una persona, per ogni progetto |
| File di progetto | `wayloop.toml` alla radice del progetto, versionato e revisionato | Il progetto |
| Valori predefiniti | Il motore | Wayloop |

`wayloop config show` elenca il valore di ogni chiave con il livello da cui proviene
([riferimento](config-show.md)).

Questa pagina descrive la configurazione come costruita dai sorgenti. I suoi contratti sono gli
snapshot degli schemi `schemas/config/project/v1.json` (il file di progetto) e
`schemas/config/user/v1.json` (il file utente), generati da un solo tipo di `wayloop-schemas`
(ADR 0030).

## I file

Il file di progetto è `wayloop.toml` nella cartella corrente, la radice del progetto. Il file
utente è, in quest'ordine:

1. `$XDG_CONFIG_HOME/wayloop/config.toml`, quando `XDG_CONFIG_HOME` contiene un percorso
   assoluto, su ogni piattaforma;
2. `$HOME/.config/wayloop/config.toml`, quando `HOME` contiene un percorso assoluto, sulle
   piattaforme diverse da Windows;
3. `%APPDATA%\wayloop\config.toml`, quando `APPDATA` contiene un percorso assoluto, su Windows.

Quando nessuno si applica, non c'è un livello utente: ogni comando avvisa con
`user_config_absent`, il cui messaggio nomina le variabili mancanti, e viene eseguito, così che
un container o un job di CI senza cartella home funzioni comunque. Un file che non esiste non è
un livello.

Entrambi i file sono documenti TOML 1.1, letti entro questi limiti:

| Limite | Valore | Quando è superato |
| --- | --- | --- |
| Dimensione di un file | 1 MiB | `config_schema`, motivo `length`, senza riga |
| Byte contati del suo documento | 8 MiB: il testo di ogni chiave e stringa, il puntatore di ogni valore e 128 byte per ogni valore | `config_schema`, motivo `length`, senza riga |
| Annidamento | 64 livelli: la radice è il livello 1, ogni tabella e array ne aggiunge uno | `config_schema`, motivo `syntax`, con la riga |

Il parser viene fermato al limite di annidamento, così un file annidato più in profondità è
rifiutato senza esaurire lo stack. Un testo che non è UTF-8 o non è TOML, una chiave o una
tabella definita due volte, un intero oltre 64 bit e un float oltre un double sono rifiutati con
`config_schema`, motivo `syntax`, e la riga dell'errore. Una data, un'ora, una data-ora, `nan` e
`inf` non hanno forma JSON: ognuno è rifiutato con `config_schema`, motivo `type`, sul suo
puntatore.

Un collegamento simbolico al posto di `wayloop.toml` non viene seguito: il file di progetto fa
parte del progetto, e un collegamento potrebbe puntare fuori da esso. Un collegamento, o
qualunque cosa non sia un file regolare, è rifiutato con `input_unreadable`, motivo `state`,
codice di uscita 3. Il file utente è un file personale: un collegamento a esso viene seguito, e
qualunque cosa non sia un file regolare è rifiutata allo stesso modo. Il percorso e la causa
sono scritti sullo standard error, mai nell'envelope. Un limite noto su Windows: la piattaforma
non può rifiutare un collegamento quando apre un file, quindi un `wayloop.toml` sostituito da un
collegamento tra il controllo del suo percorso e la sua apertura viene seguito.

La lettura di un file tiene, per il tempo dell'analisi, i token del suo testo e gli eventi del
parser accanto al suo documento: al massimo circa sei volte gli 8 MiB di un documento per un file
di 1 MiB, in proporzione alla sua dimensione.

## Sezioni e chiavi

| Sezione | Chiavi nella versione 1 | Personale |
| --- | --- | --- |
| (radice) | `approvers` | no |
| `project` | `name` | no |
| `limits` | i limiti di un'issue, come `attempts` e `turns_per_issue` | no |
| `budgets` | i budget di token dei passi | no |
| `ledger_budgets` | i budget dei documenti del ledger | no |
| `policy` | la policy del progetto, come `autonomy_profile`, e i nomi che `wayloop validate` accetta: `types`, `scopes` e `areas` | no |
| `channel` | `output_budget_tokens`, `read_only` | sì |
| `roles`, `tracker` | ancora nessuna | no |
| `executors`, `routing`, `notifications` | ancora nessuna | sì |

`wayloop config show` elenca ogni chiave, il suo valore e il suo valore predefinito. Una sezione
o una chiave sconosciuta è rifiutata con `config_schema`, motivo `unknown_field`, e il nome più
vicino in `fix`. Il file utente contiene solo sezioni personali: una chiave del progetto in esso,
alla radice o in una sezione, è rifiutata con `config_not_personal`, motivo `conflict`. Un
limite o un budget sotto il suo minimo è rifiutato con `limit_range` su ogni livello che lo
fornisce, anche uno che un livello superiore sostituisce.

Le chiavi `policy.types`, `policy.scopes` e `policy.areas` sono la policy che
[`wayloop validate`](validate.md#la-policy-del-progetto) legge: i tipi e gli scope dei commit,
liste di nomi, e le aree di epic e task, voci `{name, paths, tier}` i cui nomi sono le aree.
`policy.types` contiene al massimo 32 nomi, `policy.scopes` e `policy.areas` al massimo 256
voci ciascuna; una lista più lunga è rifiutata con `config_schema`, motivo `length`, per ogni
comando. Ciascuna è un insieme, scritto in qualsiasi ordine. `policy.types` e `policy.scopes`
hanno come valori predefiniti le liste della policy predefinita, ordinate per code point;
`policy.areas` non ha un valore predefinito. `wayloop init` registra i tipi e le aree nel
ledger, e degli scope controlla solo che nessuna voce sia ripetuta: nessuna decisione del loop
legge uno scope.

Nessuno dei due file contiene un segreto. Una chiave che ne ha bisogno si chiama `<name>_env` e
contiene il nome della variabile d'ambiente che contiene il segreto; un nome che inizia con
`WAYLOOP_` è rifiutato, poiché ogni variabile di questo tipo entra nell'input del motore.

## Variabili d'ambiente

Ogni chiave `<section>.<key>` ha una variabile, `WAYLOOP_<SECTION>_<KEY>` in maiuscolo, come
`WAYLOOP_LIMITS_ATTEMPTS` per `limits.attempts`; una chiave alla radice ha `WAYLOOP_<KEY>`, come
`WAYLOOP_APPROVERS`. Il valore di una variabile di una chiave stringa è il suo testo; ogni altro
valore si legge come testo JSON, come `4` o `["@alice"]`. La riga di comando passa ogni
variabile il cui nome inizia con `WAYLOOP_`, e nessun'altra. Una variabile che non nomina alcuna
chiave è un avviso, `config_variable_unknown`, con il nome più vicino in `fix`; il comando viene
eseguito. Una variabile della configurazione il cui nome o valore non è testo Unicode non si può
leggere: la riga di comando ne passa solo il nome, e il comando si ferma con `input_unreadable`,
motivo `state`, su `/environment`, codice di uscita 3, con il messaggio che nomina la variabile e
mai il suo valore.

Nessun valore di una variabile o di un flag compare in alcun campo di un errore, e l'hash
dell'input di `config show` non dipende dai valori delle variabili.

## Flag

`--set <section>.<key>=<value>` imposta una chiave per una chiamata, con il valore letto come per
una variabile. Si può dare più di una volta; la stessa chiave data due volte è rifiutata con
`config_schema`, motivo `duplicate`, su `/flags/<i>/key` della seconda. Un `--set` senza `=` è
un errore d'uso, codice di uscita 2.

## Una configurazione rifiutata

La configurazione è controllata prima dell'input di un comando, dopo la sua versione. Un livello
rifiutato ferma il comando con i suoi errori, codice di uscita 1, o 3 per `input_unreadable`; il
comando non legge alcun input, e `meta.input_hash` è lo SHA-256 di zero byte. Gli errori puntano
nei livelli, come li riporta `config show`: `/project/document/limits/attempts`, `/user`,
`/environment/WAYLOOP_LIMITS_ATTEMPTS`, `/flags/0/value`. Un errore del file di progetto porta
`source` con `file` `wayloop.toml` e la riga della sua chiave; un errore del file utente o
dell'ambiente non ne porta.

Un'eccezione: `wayloop version`, `wayloop steps` e `wayloop validate` vengono eseguiti senza un
file utente rifiutato, così che una persona possa sempre chiedere la versione e controllare il
progetto. Riportano un avviso `user_config_ignored` su `/user`, con il motivo del primo errore
del file e il numero dei suoi errori in `found`; `wayloop config show` elenca quegli errori. Un
file di progetto, un ambiente o un flag rifiutato li ferma comunque.
