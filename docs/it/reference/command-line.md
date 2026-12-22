---
source: reference/command-line.md
source_hash: 1d46853ab8d1
---
# La riga di comando

Il binario `wayloop` costruito da `crates/wayloop-cli` è un adattatore: legge l'input di un
comando e i livelli della configurazione, chiama il motore e stampa l'envelope che il motore
scrive. Non decide nulla da sé
([ADR 0028](https://salvo8519.github.io/wayloop/project/adr/0028-one-contract-on-every-channel/)).

## Comandi

```console
$ wayloop <command words> [--input <file|->] [--command-version <n>] [--dry-run] [--set <section>.<key>=<value>]...
$ wayloop validate [<path>...] [--base <ref>] [--command-version <n>] [--dry-run] [--set <section>.<key>=<value>]...
$ wayloop init [--run-by <handle>] [--command-version <n>] [--dry-run] [--set <section>.<key>=<value>]...
$ wayloop --version
```

Un comando si nomina con le sue parole, il suo identificativo diviso ai trattini bassi:
`config show` nomina `config_show`. I comandi sono elencati nel [riferimento](index.md).

| Opzione | Significato |
| --- | --- |
| `--input <file\|->` | L'input canonico del comando in JSON, da un file o dallo standard input (`-`). Un file nominato qui può essere un collegamento simbolico, che viene seguito |
| `--command-version <n>` | La versione del comando da eseguire, da 1; senza, viene eseguita la versione corrente ed è elencata in `meta.defaults_applied` |
| `--dry-run` | Non applica alcuna modifica, con `meta.dry_run` a true, ed elenca in `data.changes` le modifiche che il comando farebbe (`init`); un comando che non modifica nulla viene eseguito come sempre |
| `--set <section>.<key>=<value>` | Una chiave della configurazione per questa chiamata, un livello sopra l'ambiente; una volta per chiave ([Configurazione](configuration.md#flag)) |
| `--base <ref>`, `<path>...` | Solo `validate`, senza `--input` ([wayloop validate](validate.md)) |
| `--run-by <handle>` | Solo `init`, senza `--input`: l'handle del tracker della persona che lo esegue ([wayloop init](init.md)) |

`--input`, `--command-version`, `--dry-run` e `--run-by` si danno al massimo una volta. Senza
`--input`, `validate` legge gli artefatti del progetto, `init` legge ciò che esiste della sua
struttura e del suo ledger, `config show` invia come input i livelli della configurazione, e ogni
altro comando invia l'oggetto vuoto.

## Il contesto

La riga di comando passa al motore le impostazioni del canale insieme al comando: la versione
richiesta, il dry run, e se il canale è una persona a un terminale interattivo, vero quando lo
standard input è un terminale. Un comando che solo una persona può eseguire è rifiutato con
`person_only` su ogni altro canale. La modalità di sola lettura non ha un'opzione:
`--set channel.read_only=true`, la variabile `WAYLOOP_CHANNEL_READ_ONLY` o la chiave in un file
di configurazione la impostano, e un comando che modifica file, il tracker o il ledger è allora
rifiutato con `read_only` ([Codici di errore](errors.md#codici-del-canale)).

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
| 1 | L'input, la configurazione o la richiesta nel suo contesto è rifiutata (`person_only`, `read_only`) |
| 2 | La riga di comando non è compresa (`usage`): un'opzione sconosciuta, un'opzione data due volte, un `--set` senza `=`, due forme dell'input insieme |
| 3 | L'ambiente: un input, un file o una variabile non si può leggere (`input_unreadable`), oppure lo standard output non si può scrivere |
| 5 | Il motore ha fallito (`internal_error`) |

Un messaggio per una persona va sullo standard error, con i suoi caratteri di controllo e i
caratteri ignorabili per impostazione predefinita resi con escape: la riga d'uso, il percorso che
non si è potuto leggere e perché, e perché un file di configurazione non è stato aperto. Nulla è
scritto sullo standard error quando il codice di uscita è 0. I percorsi e i valori delle
variabili non entrano mai nell'envelope.
