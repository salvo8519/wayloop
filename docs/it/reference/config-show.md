---
source: reference/config-show.md
source_hash: 42545ce6da9f
---
# wayloop config show

`wayloop config show` dà la configurazione effettiva: il valore di ogni chiave, con il livello da
cui proviene, e le chiavi che non hanno un valore. Non modifica nulla. Stampa un envelope su una
riga dello standard output, come ogni comando
([ADR 0009](https://salvo8519.github.io/wayloop/project/adr/0009-contract-guidelines/), C1). I
livelli e le loro regole sono descritti in [Configurazione](configuration.md).

Questa pagina descrive la versione 1 del comando, come costruito dai sorgenti. I suoi contratti
sono gli snapshot degli schemi `schemas/commands/config_show/v1.json` (input) e
`schemas/commands/config_show/v1.output.json` (output), generati dai tipi di `wayloop-schemas`
(ADR 0030).

## Uso

```console
$ wayloop config show [--set <section>.<key>=<value>]... [--command-version <n>]
$ wayloop config show --input <file|-> [--command-version <n>]
```

Senza `--input`, la riga di comando legge da sé i livelli, come fa ogni comando: il file di
progetto `wayloop.toml` della cartella corrente, il file utente, ogni variabile il cui nome
inizia con `WAYLOOP_` e i flag `--set`, e li invia come input. Con `--input`, l'input è letto per
intero dal file o dallo standard input, e nient'altro viene letto: `--set` è allora un errore
d'uso.

## Input

L'input sono i livelli, ciascuno assente quando non c'è:

| Membro | Significato |
| --- | --- |
| `project` | Il file di progetto: `format` `document` con il suo `document`, le `lines` dei suoi valori e i suoi `foreign_values` (valori senza forma JSON, ciascuno `{pointer, toml_type}`); `unreadable` con l'`error` del parser; oppure `unopened`, un file che il canale ha trovato e non ha aperto |
| `user` | Il file utente, come `project` senza `lines`; oppure `absent` con il `reason` `no_home` quando non c'è un posto per esso |
| `environment` | Le variabili il cui nome inizia con `WAYLOOP_`, dal nome al suo testo |
| `flags` | I valori di `--set`, ciascuno `{key, value}` come testo, nell'ordine dato |
| `unreadable_variables` | I nomi delle variabili che iniziano con `WAYLOOP_` e il cui nome o valore non è testo Unicode, mai i loro valori; ciascuna è rifiutata con `input_unreadable`, motivo `state`, su `/environment` |

Gli input minimo e massimo sono quelli dei casi di contratto
[`minimal.json`](https://github.com/salvo8519/wayloop/blob/main/tests/contract/config_show/v1/minimal.json)
e
[`maximal.json`](https://github.com/salvo8519/wayloop/blob/main/tests/contract/config_show/v1/maximal.json).

`meta.input_hash` è calcolato con il valore di ogni variabile sostituito dalla stringa vuota,
così che non dipenda dai valori, segreti compresi; dipende dai loro nomi.

## Dati

| Membro | Significato |
| --- | --- |
| `values` | Ogni chiave con un valore, ordinata per chiave: `key`, `value` e `source`, uno tra `flag`, `environment`, `user_file`, `project_file` e `default` |
| `unset` | Le chiavi senza valore, ordinate; una chiave senza valore qui non è un errore |

Una chiave `<name>_env` mostra il nome della sua variabile, mai il contenuto di quella variabile.

`policy.types` e `policy.scopes` sono elencate con la fonte `default` e le liste della policy
predefinita, ordinate per code point, quando nessun livello le dà: le liste che
[`wayloop validate`](validate.md#la-policy-del-progetto) applica a un progetto la cui policy
non le dà. `policy.areas` non ha un valore predefinito ed è elencata in `unset`.

```console
$ WAYLOOP_LIMITS_ATTEMPTS=4 wayloop config show --set limits.turns_per_issue=30
```

dà `limits.attempts` 4 da `environment`, `limits.turns_per_issue` 30 da `flag`, e ogni altra
chiave dal suo file o dal suo valore predefinito.

## Errori e codici di uscita

| Codice di uscita | Quando |
| --- | --- |
| 0 | L'envelope ha `data` |
| 1 | Un livello è rifiutato (`config_schema`, `config_not_personal`, `limit_range`), l'input viola il suo schema (`command_input`), oppure `--command-version` nomina una versione che il motore non esegue |
| 2 | La riga di comando non è compresa: un'opzione sconosciuta, un `--set` senza `=`, `--set` con `--input` (`usage`) |
| 3 | Un file di configurazione è stato trovato e non aperto, una variabile della configurazione non è testo, oppure il file di `--input` non si può leggere (`input_unreadable`), oppure lo standard output non si può scrivere |
| 5 | Il motore ha fallito (`internal_error`) |

`config show` restituisce gli errori di ogni livello, file utente compreso, dove gli altri
comandi si fermano su di essi o ignorano un file utente rifiutato. I codici sono descritti in
[Errori](errors.md#codici-della-configurazione).

## Registro

`config show` non legge il ledger, non modifica nulla, non esegue il loop e non ha una lista
paginabile; i suoi dati appartengono a SPEC-0004; è idempotente, non distruttivo, non riservato
a una persona, e nello stato `preview`.
