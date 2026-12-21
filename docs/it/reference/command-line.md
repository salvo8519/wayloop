---
source: reference/command-line.md
source_hash: 0b10dbc7d635
---
# La riga di comando

Il binario `wayloop` costruito da `crates/wayloop-cli` è un adattatore: legge l'input di un
comando e i livelli della configurazione, chiama il motore e stampa l'envelope che il motore
scrive. Non decide nulla da sé
([ADR 0028](https://salvo8519.github.io/wayloop/project/adr/0028-one-contract-on-every-channel/)).

## Comandi

```console
$ wayloop <command words> [--input <file|->] [--command-version <n>] [--set <section>.<key>=<value>]...
$ wayloop validate [<path>...] [--base <ref>] [--command-version <n>] [--set <section>.<key>=<value>]...
$ wayloop --version
```

Un comando si nomina con le sue parole, il suo identificativo diviso ai trattini bassi:
`config show` nomina `config_show`. I comandi sono elencati nel [riferimento](index.md).

| Opzione | Significato |
| --- | --- |
| `--input <file\|->` | L'input canonico del comando in JSON, da un file o dallo standard input (`-`). Un file nominato qui può essere un collegamento simbolico, che viene seguito |
| `--command-version <n>` | La versione del comando da eseguire, da 1; senza, viene eseguita la versione corrente ed è elencata in `meta.defaults_applied` |
| `--set <section>.<key>=<value>` | Una chiave della configurazione per questa chiamata, un livello sopra l'ambiente; una volta per chiave ([Configurazione](configuration.md#flag)) |
| `--base <ref>`, `<path>...` | Solo `validate`, senza `--input` ([wayloop validate](validate.md)) |

`--input` e `--command-version` si danno al massimo una volta. Senza `--input`, `validate` legge
gli artefatti del progetto, `config show` invia come input i livelli della configurazione, e ogni
altro comando invia l'oggetto vuoto.

## La configurazione

Prima di ogni comando, la riga di comando legge i livelli della configurazione: il file di
progetto `wayloop.toml` della cartella corrente, il file utente, ogni variabile d'ambiente il cui
nome inizia con `WAYLOOP_` e nessun'altra, e i flag `--set`. Li passa al motore, che li controlla
dopo la versione del comando e prima del suo input ([Configurazione](configuration.md)).
`config show` con `--input` non ne legge nessuno.

## Output

Ogni esito stampa un envelope su una riga dello standard output, esattamente come lo scrive il
motore, e il comando esce con il codice di uscita dell'envelope
([ADR 0009](https://salvo8519.github.io/wayloop/project/adr/0009-contract-guidelines/), C7):

| Codice di uscita | Significato |
| --- | --- |
| 0 | Successo: l'envelope ha `data` |
| 1 | L'input o la configurazione è rifiutato |
| 2 | La riga di comando non è compresa (`usage`): un'opzione sconosciuta, un'opzione data due volte, un `--set` senza `=`, due forme dell'input insieme |
| 3 | L'ambiente: un input, un file o una variabile non si può leggere (`input_unreadable`), oppure lo standard output non si può scrivere |
| 5 | Il motore ha fallito (`internal_error`) |

Un messaggio per una persona va sullo standard error, con i suoi caratteri di controllo e i
caratteri ignorabili per impostazione predefinita resi con escape: la riga d'uso, il percorso che
non si è potuto leggere e perché, e perché un file di configurazione non è stato aperto. Nulla è
scritto sullo standard error quando il codice di uscita è 0. I percorsi e i valori delle
variabili non entrano mai nell'envelope.
