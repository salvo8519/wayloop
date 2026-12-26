---
source: reference/index.md
source_hash: da5ae42e566e
---
# Riferimento

Questa sezione raccoglie il riferimento dei comandi, dei contratti JSON e dei codici di errore
di Wayloop. Non c'è ancora una release; ciò che viene dopo è nella [roadmap](https://salvo8519.github.io/wayloop/project/roadmap/).

## Comandi di una build dai sorgenti

Il binario `wayloop` costruito da `crates/wayloop-cli` risponde ai comandi qui sotto, i comandi
del registro del motore. Ognuno stampa un envelope su una riga dello standard output, con
`data` quando riesce e `error` altrimenti, ed esce con il codice di uscita dell'envelope. Ognuno
prende il suo input da `--input <file|->`, la versione del comando da `--command-version <n>` e
chiavi della configurazione da `--set <section>.<key>=<value>`; senza `--input`, `version` e
`steps` inviano l'oggetto vuoto, `validate` legge il progetto, `init` legge ciò che esiste della
sua struttura e del suo ledger, e `config show` invia i livelli della configurazione. Ogni comando legge prima la configurazione
([Configurazione](configuration.md)); le opzioni e l'output sono descritti in
[La riga di comando](command-line.md).

| Comando | Dati | Pagina |
| --- | --- | --- |
| `wayloop version` (anche `wayloop --version`) | Il nome del motore; la sua versione è `meta.engine_version` | [wayloop version e wayloop steps](version.md) |
| `wayloop steps` | Gli identificativi dei passi del ciclo di un'issue, in ordine | [wayloop version e wayloop steps](version.md) |
| `wayloop validate` | La validazione di un insieme di artefatti e di input | [wayloop validate](validate.md) |
| `wayloop config show` | Il valore di ogni chiave della configurazione con la sua fonte, e le chiavi senza valore | [wayloop config show](config-show.md) |
| `wayloop init` | Le modifiche che creano la struttura di un progetto e il suo ledger | [wayloop init](init.md) |

Un comando di più parole, come `config show`, si nomina con le sue parole, il suo identificativo
`config_show` diviso ai trattini bassi; l'identificativo scritto come una parola sola non nomina
alcun comando. Qualunque altro comando, o nessun comando, stampa sullo
standard output l'envelope di un errore d'uso (codice `usage`, descritto in
[wayloop validate](validate.md#errori)) il cui `command` è la prima parola data, stampa una riga
d'uso sullo standard error ed esce con codice 2:

```console
$ cargo run -q -p wayloop-cli 2>&1 >/dev/null
wayloop: No command was given. Commands: config show, init, steps, validate, version, each with [--input <file|->] [--command-version <n>] [--dry-run] [--set <section>.<key>=<value>]...; validate also [<path>...] [--base <ref>] without --input; init also --run-by <handle> without --input.
```

Quando lo standard output non si può scrivere, per esempio perché l'estremità in lettura di
una pipe è chiusa, il comando stampa la causa sullo standard error ed esce con codice 3, un
errore d'ambiente. I codici di uscita seguono
l'[ADR 0009](https://salvo8519.github.io/wayloop/project/adr/0009-contract-guidelines/) (C7).

Gli identificativi dei passi che dà `wayloop steps` sono descritti in
[wayloop version e wayloop steps](version.md). Le altre grafie, come le etichette del tracker
delle issue, sono prodotte dagli adattatori a partire da questi valori. Aggiungere un passo è una
modifica additiva; rinominare o rimuovere un passo è una modifica incompatibile del contratto.

## Contratti JSON

Gli schemi dei contratti sono pubblicati con questo sito, ciascuno all'URL del suo `$id`, sotto
`https://salvo8519.github.io/wayloop/schemas/`. La storia di ogni contratto, con i file di ogni
versione e il loro SHA-256, è in `schemas/index.json` allo stesso indirizzo, e in `index.json`
nella cartella di ciascun contratto.

| Contratto | Storia, con la versione corrente e il file di ogni versione |
| --- | --- |
| Brief ([wayloop validate](validate.md)) | `schemas/artifacts/brief/index.json` |
| Verbale del comitato ([wayloop validate](validate.md)) | `schemas/artifacts/council_report/index.json` |
| Issue di gate ([wayloop validate](validate.md)) | `schemas/artifacts/gate/index.json` |
| Milestone ([wayloop validate](validate.md)) | `schemas/artifacts/milestone/index.json` |
| Epic ([wayloop validate](validate.md)) | `schemas/artifacts/epic/index.json` |
| User story ([wayloop validate](validate.md)) | `schemas/artifacts/story/index.json` |
| Specifica viva, in forma normalizzata ([wayloop validate](validate.md)) | `schemas/artifacts/specification/index.json` |
| Modifica a delta ([wayloop validate](validate.md)) | `schemas/artifacts/change/index.json` |
| Task ([wayloop validate](validate.md)) | `schemas/artifacts/task/index.json` |
| Record e input di passaggio di mano ([wayloop validate](validate.md)) | `schemas/artifacts/handover/index.json` |
| Input pull request ([wayloop validate](validate.md#input-pull-request-e-commit)) | `schemas/inputs/pull_request/index.json` |
| Input commit ([wayloop validate](validate.md#input-pull-request-e-commit)) | `schemas/inputs/commit/index.json` |
| Input e risultato di `wayloop validate` ([wayloop validate](validate.md)) | `schemas/commands/validate/index.json` |
| Input e risultato di `wayloop version` ([wayloop version e wayloop steps](version.md)) | `schemas/commands/version/index.json` |
| Input e risultato di `wayloop steps` ([wayloop version e wayloop steps](version.md)) | `schemas/commands/steps/index.json` |
| Envelope del risultato di ogni comando ([ADR 0009](https://salvo8519.github.io/wayloop/project/adr/0009-contract-guidelines/), C1) | `schemas/envelope/result/index.json` |
| Evento del ledger, un contratto per tipo ([Ledger](../concepts/ledger.md)) | `schemas/events/<kind>/index.json` |
| Proiezione `state.yaml` del ledger: la revisione, il `seq` e lo stato del motore per valori, con le dimensioni dei membri che crescono con il ledger ([Ledger](../concepts/ledger.md)) | `schemas/ledger/projection/index.json` |
| Stato del motore come lo contiene uno snapshot: lo stesso stato con quei membri per intero, e senza la mappa degli eventi del segmento. Il motore controlla le regole che il suo schema non può esprimere quando scrive lo stato e quando lo rilegge: un dispatch di `review` dà i suoi elementi dovuti, uno di `verify` entrambe le liste o nessuna, e ogni elemento dovuto è un elemento della checklist ([Ledger](../concepts/ledger.md)) | `schemas/ledger/state/index.json` |
| Risultato del passo `pull_request`: la pull request e la head del suo branch dopo il passo, obbligatoria | `schemas/results/pull_request/index.json` |
| Risultato dei passi `reanalysis`, `checklist`, `build` e `review`: il contesto, le decisioni, le voci dichiarate e le marcature sulle voci già definite, e una domanda di un agente | `schemas/results/<step>/index.json` |
| Risultato del passo `counter_review`: gli stessi membri e le obiezioni, ognuna con la decisione che la risolve | `schemas/results/counter_review/index.json` |
| Risultato del passo `verify`: la head verificata, la conclusione di ogni controllo del dispatch, i fatti di ogni voce che elenca e il primo errore di un fallimento, al massimo 1.000 caratteri, il limite di ogni `first_error` | `schemas/results/verify/index.json` |

Lo schema di un evento è la sua intestazione, comune a ogni tipo, con il payload del suo tipo e
le costanti `kind` e `schema_version` del suo contratto. I tipi registrati sono
`approval_recorded`, `artifact_status_changed`, `attempt_failed`, `branch_changes_observed`,
`budget_exhausted`, `budget_restored`, `checklist_item_checked`, `checklist_item_confirmed`,
`checklist_item_refuted`, `checklist_items_defined`, `checkout_acquired`, `checkout_released`,
`coverage_planned`, `coverage_verdict`, `executor_call_recorded`, `gate_bypassed`,
`gate_opened`, `gate_resolved`, `gate_waived`, `gate_withdrawn`, `handover_recorded`,
`hold_removed`, `input_ignored`, `issue_blocked`, `issue_done`, `issue_unblocked`, `lease_renewed`,
`ledger_created`, `limits_set`, `min_engine_version_raised`, `plan_observed`, `policy_set`,
`pull_request_checks_completed`, `pull_request_closed`, `pull_request_merged`,
`pull_request_opened`, `pull_request_reopened`, `pull_request_review_submitted`,
`pull_request_synchronized`, `question_answered`, `reconciliation_required`, `result_rejected`,
`ruling_recorded`, `session_ended`, `session_started`, `step_completed`, `step_failed`,
`step_retried`, `step_started` e `torn_tail_discarded`. Un tipo non registrato non viene letto.
Ogni modifica di una versione rilasciata di un contratto di evento è una nuova versione, anche
quando è additiva, perché un motore precedente rifiuta un membro che non conosce. I codici di
errore portati dagli eventi, e quelli delle guardie della macchina a stati, sono in
[Codici di errore del ledger e della macchina a stati](errors.md).

Un elemento di tipo task di `plan_observed` porta il suo `title`, obbligatorio, come lo dà il
tracker: il motore ne deriva il branch del claim del task, mai dal claim.

Un `pull_request_opened` porta `closing_issues`, obbligatorio: le issue che il suo corpo chiude
con una parola chiave di chiusura, lette come `wayloop validate` legge i collegamenti di una pull
request, ordinate per numero, ciascuna una volta, `[]` quando non ne chiude nessuna, e al più
due: quando il corpo ne chiude più di una, le prime due nell'ordine del corpo, dove la lettura si
ferma. Il corpo resta sul tracker.

Un `gate_waived` di una domanda porta la risoluzione fissa della sua categoria. Per una domanda
`lane_overlap`, la risoluzione è letta dalle opzioni della domanda: `rebuild` quando offre
`rebuild`, altrimenti `wait` quando offre `wait`; una domanda che non offre nessuna delle due non
è oggetto di deroga, e il suo gate è aperto per una persona.

L'identificativo di una voce di una checklist è nel formato con nome `item-id`, `C` e un numero
da 1 a 4294967295 senza zeri iniziali, e gli elenchi di identificativi sono ordinati per quel
numero, `C9` prima di `C10`. Una voce è `{id, phase, kind}` con l'unico membro target del suo
tipo di prova: `check` per `command`, il nome di un check come lo nomina la policy; `path`
per `file`, un percorso del progetto; `test` per `test`, `{file, name}`; `requirement` per
`requirement`, un requisito `<spec>/R<k>` o un criterio di accettazione `<spec>/R<k>/AC<k>`, nel
formato con nome `requirement-ref`. Una scelta tra membri è scritta come un discriminante e il
membro che esso nomina, e gli altri membri sono rifiutati: la prova di una spunta nomina la
sua `form` (`head_sha`, `red_commit` o `citations`), e un'approvazione nomina ciò che approva,
`approves` (`gate` o `status_change`).

La domanda di un gate di tipo `question` nomina, per la categoria `lane_overlap`, la corsia
(`lane`) del cui lavoro attivo i percorsi modificati si sovrappongono e i percorsi sovrapposti
(`paths`), almeno uno; entrambi sono rifiutati per ogni altra categoria. Ogni rimozione di un
blocco è registrata da `hold_removed`, con il motivo del blocco, il suo gate per una domanda e lo
stato finale dell'issue dopo l'intero input, lo stesso per ogni rimozione di uno stesso input; la
rimozione dell'ultimo blocco è seguita da `issue_unblocked`, che fa riprendere l'issue da quello
stato e non ripete il motivo del blocco.

Una versione, una volta rilasciata, cambia solo in modo additivo: un nuovo membro facoltativo
di input, un nuovo membro di output, un nuovo valore di `enum`. Ogni altra modifica è una nuova
versione, pubblicata accanto alla precedente, che non cambia mai. I client accettano membri e
valori di `enum` che non conoscono ([ADR 0009](https://salvo8519.github.io/wayloop/project/adr/0009-contract-guidelines/), C5).
