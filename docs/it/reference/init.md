---
source: reference/init.md
source_hash: 0c6c3ee7178c
---
# wayloop init

`wayloop init` crea la struttura di un progetto e il suo ledger. Scrive le cartelle dove vivono
gli artefatti, la costituzione e i modelli di una specifica, e registra la prima configurazione
del progetto in un nuovo ledger. Una persona lo esegue una volta per clone, da un terminale
interattivo. Stampa un envelope su una riga dello standard output, come ogni comando
([ADR 0009](https://salvo8519.github.io/wayloop/project/adr/0009-contract-guidelines/), C1).

Questa pagina descrive la versione 1 del comando, come costruito dai sorgenti. I suoi contratti
sono gli snapshot degli schemi `schemas/commands/init/v1.json` (input) e
`schemas/commands/init/v1.output.json` (output), generati dai tipi di `wayloop-schemas`
(ADR 0030).

## Uso

```console
$ wayloop init --run-by <handle> [--dry-run] [--set <section>.<key>=<value>]... [--command-version <n>]
$ wayloop init --input <file|-> [--dry-run] [--command-version <n>]
```

Eseguilo alla radice di un repository git. In un repository senza `wayloop.toml`, scrive un
`wayloop.toml` guida e nient'altro: gli approvatori contengono l'handle di `--run-by`, il nome
del progetto è dedotto dal nome della cartella radice quando dà un nome valido, e ogni budget di
token e i controlli di `verify` sono lasciati come commenti marcati `TO FILL`, perché Wayloop non
sceglie mai un budget e i nomi dei controlli sono propri del progetto. La sezione `[policy]`
della guida mostra anche `types`, `scopes` e `areas` come esempi commentati, che non sono
valori da compilare: sono i nomi che `wayloop validate` accetta
([validate](validate.md#la-policy-del-progetto)). I dati elencano le chiavi
ancora da compilare in `to_fill`. Compilale ed esegui di nuovo `wayloop init`: prima che siano
compilate, l'esecuzione è rifiutata con i codici dei membri mancanti (`budget_missing`,
`verify_checks_empty`). Un `wayloop.toml` compilato nomina gli approvatori, il nome del
progetto, ogni budget di token e i controlli di `verify`:

```toml
approvers = ["@maintainer"]

[project]
name = "demo"

[budgets]
council = 1000000
planning = 1000000
sprint = 1000000
milestone = 1000000
issue = 1000000

[policy]
verify_checks = ["rust"]
```

I budget di token e i controlli di `verify` non hanno un valore predefinito: senza di essi il
comando è rifiutato e nulla viene scritto. Ogni limite, budget del ledger e membro
dell'autonomia che il file non dà prende il suo valore predefinito, elencato in
`meta.defaults_applied` ([Configurazione](configuration.md)). Lo stesso vale per i tipi di
commit e di branch, `policy.types`: senza di essi, la prima policy registra i tipi della policy
predefinita (`build`, `chore`, `ci`, `docs`, `feat`, `fix`, `perf`, `refactor`, `revert`,
`test`). Se dati, contengono almeno un tipo: una lista vuota è rifiutata con
`policy_types_empty`.

Gli scope dei commit, `policy.scopes`, e i nomi delle aree, `policy.areas`, sono letti da
`wayloop validate` dallo stesso file. `wayloop init` registra le aree e non registra gli
scope, per i quali non elenca alcun valore predefinito: nessuna decisione del loop legge uno
scope. Un progetto che non dà alcuna area non ne ha, e `wayloop validate` rifiuta allora ogni
epic e ogni task: indica quindi le aree del progetto prima di scriverne il piano.

Queste liste della policy sono insiemi: `areas` con i `paths` di ogni area, `skips` con gli
`steps` di ogni salto, `waived_gates` e `kept_gates` con i `tiers` e le `categories` di ogni
voce, `security_sensitive_paths`, `required_checks`, `verify_checks`, `scopes` e `types`. Si scrivono in
qualsiasi ordine, e la policy le registra ordinate. Una voce data due volte, come lo stesso
tipo, scope, controllo, percorso o tier scritto due volte, due aree con lo stesso nome o due voci dello
stesso tipo, è rifiutata con `policy_entry_duplicate` alla voce successiva. `path_tiers` non è
un insieme: è registrata come data.

## Cosa crea

| Percorso | Contenuto |
| --- | --- |
| `plan/briefs/README.md` | Che cosa contiene la cartella dei brief |
| `plan/council/README.md` | Che cosa contiene la cartella dei rapporti del consiglio |
| `plan/items/README.md` | Che cosa contiene la cartella degli elementi del piano |
| `specs/constitution.md` | Una costituzione da adattare |
| `specs/_templates/spec.md`, `plan.md`, `tasks.md` | I modelli di una specifica, del suo piano e dei suoi task |
| Il ledger sotto `<git common dir>/wayloop/` | `ledger_created`, il primo `limits_set` e il primo `policy_set`, scritti insieme, poi la proiezione `state.yaml` del loro stato ([Ledger](../concepts/ledger.md)); una proiezione che lo storage rifiuta viene segnalata con l'avviso `projection_not_current`, e il ledger resta creato |

`wayloop validate` non legge nessuno di questi file come un artefatto, quindi un progetto dopo
`wayloop init` lo supera.

Un file che esiste non viene mai scritto. Quando ha lo stesso contenuto, non succede nulla;
quando ha un altro contenuto, o non è un file regolare raggiunto senza un collegamento
simbolico, viene mantenuto e segnalato con l'avviso `init_conflict`, e il resto della struttura
viene comunque creato. Nessun file viene scritto fuori dalla radice del progetto o attraverso un
collegamento simbolico. Limite noto: ogni cartella è controllata prima che il livello successivo
sia creato per percorso, quindi un processo eseguito nello stesso momento che sostituisce una
cartella controllata con un collegamento simbolico può far passare una creazione attraverso di
esso; un file esistente non viene comunque mai sovrascritto.

Quando un ledger esiste, il comando non vi registra nulla e lo dice con `ledger_exists` vero;
il ledger viene comunque caricato, così che un ledger rotto o non supportato sia segnalato con
il suo codice. Una seconda esecuzione sullo stesso progetto quindi non modifica nulla.

## Input

Senza `--input`, la riga di comando raccoglie l'input:

| Membro | Significato |
| --- | --- |
| `run_by` | L'handle del tracker della persona che esegue il comando, da `--run-by`; l'approvatore della prima configurazione. Senza di esso il comando è rifiutato su `/run_by` |
| `ledger_id` | L'identificatore del nuovo ledger, un UUID di versione 4 da byte casuali del sistema operativo |
| `at` | L'ora degli eventi di genesi, dall'orologio, in secondi interi di UTC |
| `ledger` | `absent`, oppure `present` quando un ledger esiste ed è stato caricato |
| `root_name` | Il nome della cartella alla radice del progetto, da cui si deduce il nome del progetto di un `wayloop.toml` guida |
| `found` | I file della struttura che esistono, ciascuno `{path, sha256}`; `sha256` è assente per un percorso che non è un file regolare raggiunto senza un collegamento simbolico, che non si può leggere, o che è più grande di 1 MiB |

Con `--input`, l'input è letto dal file o dallo standard input, e l'esecuzione è applicata
allo stesso modo; quando il suo `ledger` o il suo `found` contraddice ciò che esiste sul disco,
è rifiutato con `command_input`, motivo `conflict`, su `/ledger` o `/found`, prima che nulla
venga scritto. Gli input minimo e massimo sono quelli dei casi di contratto
[`minimal.json`](https://github.com/salvo8519/wayloop/blob/main/tests/contract/init/v1/minimal.json)
e
[`maximal.json`](https://github.com/salvo8519/wayloop/blob/main/tests/contract/init/v1/maximal.json).

## Dati

| Membro | Significato |
| --- | --- |
| `changes` | Le modifiche dell'esecuzione nell'ordine in cui sono applicate: ogni file da creare, `{target: file, action: create, path}`, poi ogni evento di un nuovo ledger, `{target: ledger, action: append, kind}`; vuota quando la struttura e il ledger esistono |
| `ledger_exists` | Se un ledger esisteva prima dell'esecuzione |
| `to_fill` | Presente solo quando il progetto non ha un `wayloop.toml`: l'esecuzione scrive la guida (in un'esecuzione di prova, la scriverebbe) come sua unica modifica. Le chiavi ancora da compilare, come `budgets.sprint`, ordinate |

Un'esecuzione di prova (`--dry-run`) elenca le stesse modifiche con `meta.dry_run` vero e non ne
applica nessuna.

```console
$ wayloop init --run-by @maintainer --dry-run
```

elenca i sette file e i tre eventi, e non scrive nulla.

## Errori e codici di uscita

| Codice di uscita | Quando |
| --- | --- |
| 0 | L'envelope ha `data`; un file mantenuto è un avviso `init_conflict`; un `wayloop.toml` guida, scritto o, in un'esecuzione di prova, da scrivere, elenca `to_fill` |
| 1 | La configurazione è rifiutata (dal suo schema, o dai controlli della prima configurazione: `approvers_empty`, `budget_missing`, `limit_range`, `project_name_invalid`, `verify_checks_empty` e i codici della policy), l'input è rifiutato (`command_input`), il canale non è una persona a un terminale interattivo (`person_only`), oppure è in vigore la modalità di sola lettura (`read_only`) |
| 2 | La riga di comando non è compresa, per esempio `--run-by` con `--input` (`usage`) |
| 3 | Il progetto non è in un repository git, l'orologio o i byte casuali non si possono leggere, oppure il file di `--input` non si può leggere (`input_unreadable`); un file o il ledger non si può scrivere (`storage_failed`); il ledger è bloccato (`ledger_locked`); il ledger esiste e non si carica, perché è rotto o questa versione non sa leggerlo (un codice del suo loader, come `ledger_line_malformed` o `ledger_format_unknown`); oppure lo standard output non si può scrivere |
| 5 | Il motore ha fallito (`internal_error`) |

Un ledger che esiste e non si può caricare è segnalato con il suo codice, come
`ledger_line_malformed`, con in `source` la riga del ledger su cui il loader si è fermato e con
codice di uscita 3, al posto dei dati; non viene scritto nulla. Quando una scrittura
fallisce, ciò che è stato scritto prima resta, e una seconda esecuzione completa la struttura. I
codici sono descritti in [Errori](errors.md).

| Codice | Motivo | Gravità | Puntatore | Significato |
| --- | --- | --- | --- | --- |
| `init_conflict` | `conflict` | avviso | `/found/<i>` | Il file della struttura in quella voce di `found` esiste con un altro contenuto, o non è un file regolare raggiunto senza un collegamento simbolico: viene mantenuto, e nulla viene scritto nel suo percorso |

## Registro

`init` non legge il ledger come suo input, modifica file e il ledger, non esegue il loop e non
ha una lista paginabile; i suoi dati appartengono a SPEC-0001; è riservato a una persona, non
idempotente, non distruttivo, e nello stato `preview`. Nessun canale oltre alla riga di comando
a un terminale interattivo lo espone, quindi non ha una definizione di tool.
