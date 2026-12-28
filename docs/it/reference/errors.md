---
source: reference/errors.md
source_hash: b2b79f7c9e85
---
# Codici di errore del ledger, della macchina a stati, del canale e della configurazione

Alcuni codici del report degli errori dell'[ADR 0009](https://salvo8519.github.io/wayloop/project/adr/0009-contract-guidelines/)
(C3) sono portati da un evento del ledger anziché dall'envelope di un comando: un risultato o
un'osservazione che il motore non rifiuta viene registrato, con il suo codice, da
`result_rejected` o `input_ignored`. I codici qui sotto sono definiti con i contratti degli eventi
(`wayloop-schemas`) o con le guardie della macchina a stati (`wayloop-core`, SPEC-0002 sezione
Errors), ciascuno con un solo significato e, quando ce l'ha, l'unica forma del suo membro `found`.
I codici di `wayloop validate` sono nella sua pagina ([wayloop validate](validate.md#errori)).

| Codice | Motivo | Registrato da | `expected` | `found` | Significato |
| --- | --- | --- | --- | --- | --- |
| `result_head_mismatch` | `state` | `result_rejected` | Nessuno per il risultato di `verify`; per il risultato di `pull_request`, la head che `verify` ha verificato | La head nominata dal risultato: il nome completo di un commit, 40 o 64 cifre esadecimali minuscole, e nessun'altra forma | Un risultato nomina una head diversa da quella che il suo passo deve controllare o produrre: `verify` nomina una head che la pull request ha lasciato, oppure la head registrata mentre un controllo obbligatorio fallito chiede una nuova head (`head_pending`, SPEC-0002 Q23); `pull_request` nomina una head diversa dalla head verificata mentre la pull request non si è mossa dopo `verify` |
| `head_unchanged` | `state` | `input_ignored` | La head registrata | Nessuno | Un `pull_request_synchronized` nomina la head già registrata per la pull request; nient'altro cambia |
| `checklist_items_unchecked` | `missing` | `result_rejected` | Le voci della fase non spuntate | Nessuno | Un risultato porterebbe l'issue fuori da una fase del ciclo mentre una voce di quella fase non è spuntata |
| `checklist_confirmation_missing` | `missing` | `result_rejected` | Le voci in attesa del dispatch di `review` a cui il risultato non risponde | Nessuno | Un risultato di un dispatch di `review` non risponde, `confirmed` o `refuted`, a ogni voce in attesa della sua conferma |
| `checklist_item_invalid` | `enum`, `missing`, `conflict`, `requires`, `state`, `length` | `result_rejected` | Per `enum`, le fasi che il passo può dichiarare (vuoto per una lente di `review`), la forma della prova del tipo della voce, o il tipo della voce; nessuno per gli altri motivi | Solo per `length`: il numero che raggiungerebbero le voci dichiarate dagli agenti per la issue, un intero | Una voce della parte checklist di un risultato che le regole delle checklist non ammettono, al pointer della voce: `enum`, una voce di una fase che il passo non può dichiarare, una prova di forma diversa da quella del tipo della voce, o una voce della verifica di un altro tipo; `missing`, una voce di `exploration` o `analysis_and_planning` dichiarata senza `evidence`; `conflict`, `evidence` su una voce dichiarata la cui fase il passo non spunta; `requires`, un target o un'unità di `covers` che il task o la policy non ammettono; `state`, una voce non definita, la spunta di una voce non aperta, una conferma di una voce non in attesa, una confutazione che R71 non accetta, o una voce della verifica che il dispatch di `verify` non elenca; `length`, voci dichiarate che porterebbero le voci dichiarate dagli agenti per la issue oltre 1.024 (`ISSUE_ITEMS_MAX`), senza contare le voci derivate dal motore |
| `checks_incomplete` | `missing` | `result_rejected` | I controlli di `checks` e le voci di `items_due` del dispatch di `verify` che il risultato non riporta | Nessuno | Un risultato riuscito di `verify` non riporta ogni controllo e ogni voce che il suo dispatch elenca; un risultato fallito non è mai rifiutato per questo |
| `check_unexpected` | `enum` | `result_rejected` | I controlli di `checks` del dispatch di `verify` | Nessuno | Un risultato di `verify`, riuscito o fallito, nomina un controllo che il suo dispatch non elenca; verificato prima di leggere il risultato come riuscito o fallito, così che i controlli falliti di un tentativo siano sempre controlli del dispatch |
| `question_below_threshold` | `range` | `result_rejected` | Nessuno | I `redo_turns` dati dalla domanda, un intero | Una domanda delle categorie `decision` e `methodology_choice` dichiara meno `redo_turns` di `limits.question_min_redo_turns` |
| `question_limit` | `range` | `result_rejected` | Nessuno | Il numero di domande delle categorie `decision` e `methodology_choice` registrate per l'issue, un intero | Viene posta un'ulteriore domanda di quelle categorie quando ne sono già registrate `limits.questions_per_issue` per l'issue |
| `context_not_fresh` | `conflict` | `result_rejected` | Nessuno | Nessuno | Il contesto che un risultato nomina, in `/context`, non è il dispatch a cui risponde |
| `result_kind_mismatch` | `enum` | `result_rejected` | I tipi e gli esiti di risultato che il passo del dispatch accetta | Nessuno | Un risultato di un tipo o di un esito che il passo del suo dispatch non accetta |
| `result_schema` | I motivi dell'interprete degli schemi: `missing`, `unknown_field`, `type`, `enum`, `length`, `range`, `syntax`, `requires`; e dei tipi dei contratti: `duplicate`, `conflict` | `result_rejected` | Come li fornisce l'interprete degli schemi | Nessuno | Un risultato non valido rispetto allo schema del suo passo, per esempio una lista di marcature fuori ordine (`syntax`) o con una voce ripetuta (`duplicate`), o un membro che un'altra scelta della voce richiede (`conflict`) |
| `checkout_mismatch` | `conflict` | `result_rejected` | I nomi del branch e del worktree del checkout | Nessuno | Il risultato di `claim` nomina un branch o un worktree diversi da quelli che il motore ha derivato per il checkout |
| `checklist_incomplete` | `missing` | `result_rejected` | Le unità di copertura del task che nessun `covers` di una voce `test` nomina, poi i requisiti citati senza criteri di accettazione che nessuna voce `requirement` di `development` ha come target, ogni lista in ordine di code point | Nessuno | La checklist dopo il risultato di `checklist` non copre il task |
| `objection_unruled` | `missing` | `result_rejected` | Nessuno; le obiezioni senza decisione in `pointers` | Nessuno | Il risultato di `counter_review` lascia un'obiezione senza decisione e non solleva una domanda |
| `vote_missing` | `missing` | `result_rejected` | Le unità di copertura senza voto | Nessuno | Il risultato di una lente di `review` non dà un voto per ogni unità di copertura |
| `question_invalid` | `missing` | `result_rejected` | I membri mancanti della domanda | Nessuno | Una domanda senza il suo contesto, le sue opzioni con il loro costo o la sua raccomandazione |
| `verdict_commit_stale` | Definito da SPEC-0003 (R17) | `result_rejected` | Come lo fornisce SPEC-0003 | Nessuno | La prova di un verdetto è stata prodotta su un commit diverso dalla head che giudica |
| `verdict_tree_dirty` | Definito da SPEC-0003 (R17) | `result_rejected` | Come lo fornisce SPEC-0003 | Nessuno | La prova di un verdetto è stata prodotta su un working tree con modifiche non committate |
| `actor_not_authorised` | `requires` | `input_ignored` | Nessuno | Nessuno | Un'approvazione, una risposta, una review o una richiesta di una persona che non è un approvatore registrato |
| `option_unknown` | `enum` | `input_ignored` | `retry`, `stop` per `repeated_failure`; `proceed`, `rebuild` in `build` o in uno stato successivo e, finché l'issue non ha una pull request, `wait` per `lane_overlap` | Nessuno | Una risposta che non è una delle opzioni fisse della sua domanda |
| `subject_invalid` | `requires` | `input_ignored` | Nessuno | Nessuno | L'approvazione di un gate il cui oggetto non è valido; il primo errore dell'oggetto in `message` |
| `question_unanswered` | `requires` | `input_ignored` | Nessuno | Nessuno | L'approvazione di un verbale del comitato con una domanda senza risposta |
| `checks_not_green` | `requires` | `input_ignored` | Nessuno | Nessuno | L'approvazione di un gate di merge mentre i controlli richiesti non sono tutti `success` alla head registrata |
| `plan_changed` | `requires` | `input_ignored` | Nessuno | Nessuno | L'approvazione di una modifica della roadmap che non si applica più al piano corrente |
| `proposal_hash_mismatch` | `conflict` | `input_ignored` | Lo SHA-256 della proposta del gate | Nessuno | Il contenuto che un'approvazione porta non corrisponde alla proposta del suo gate |
| `configuration_unchanged` | `requires` | `input_ignored` | Nessuno | Nessuno | L'approvazione di un gate di configurazione la cui proposta non differisce più dalla configurazione registrata |
| `transition_refused` | Definito da SPEC-0001 (R13) | `input_ignored` | Come lo fornisce SPEC-0001 | Nessuno | Un cambio di stato che una persona chiede e che il tipo di artefatto non consente |
| `head_stale` | `stale` | `input_ignored` | La head registrata | Nessuno | Un'esecuzione dei controlli o una review nomina una head che la pull request aveva in precedenza; le conclusioni di un'esecuzione dei controlli sono conservate a quella head |
| `no_effect` | `state` | `input_ignored` | Nessuno | Nessuno | Un'osservazione che non cambia nulla |

La macchina a stati (`wayloop-core`, SPEC-0002 sezione Errors) definisce anche codici che nessun
evento porta, per le sue guardie e per la configurazione data da `wayloop init` e da un'esecuzione:
un rifiuto è l'esito rifiutato del comando che rifiuta, e non viene registrato nulla; un codice di
disponibilità indica perché una issue non è pronta per essere presa in carico. Ciascuno mantiene
un solo significato:

| Codice | Motivo | Gravità | `expected` | `found` | Significato |
| --- | --- | --- | --- | --- | --- |
| `dispatch_stale` | `stale` | rifiuto | Il dispatch aperto, quando esiste | Nessuno | Un risultato nomina un dispatch che non è il dispatch aperto della sua issue |
| `step_mismatch` | `state` | rifiuto | Lo stato corrente | Nessuno | Un comando per un passo diverso dallo stato corrente della issue |
| `session_not_open` | `state` | rifiuto | Nessuno | Nessuno | Una presa in carico in una sessione non aperta |
| `transition_not_allowed` | `state` | rifiuto, disponibilità | Gli stati da cui la transizione è consentita | Nessuno | Un input che nessuna transizione dello stato corrente accetta, o la presa in carico di una issue `done` o `superseded` |
| `issue_on_hold` | `state` | disponibilità, rifiuto | Nessuno | Nessuno | La issue ha un blocco: non è pronta e nessun nuovo dispatch parte |
| `checkout_held` | `conflict` (SPEC-0003 R10) | disponibilità | Nessuno | `{holder, lease_ends_at}`: il detentore del checkout, un identificatore di attore, e la fine del lease della sua sessione, un `Timestamp` | La issue è in checkout presso una sessione |
| `checkout_not_held` | `state` (SPEC-0003 R48) | rifiuto | Nessuno | Il detentore del checkout della issue, o della sessione nominata, un identificatore di attore; assente quando la issue non ha checkout | Il mittente non detiene il checkout o la sessione su cui agisce |
| `lane_busy` | `conflict` | disponibilità | Nessuno | La issue che occupa la corsia, un numero di issue | Un'altra issue occupa la corsia della issue, o la corsia che la issue attende |
| `not_in_lane` | `missing` | disponibilità | Nessuno | Nessuno | La issue non è in nessuna corsia, o la sua area non è un'area della policy registrata |
| `awaiting_external` | `state` | disponibilità | Nessuno | Nessuno | La issue attende una persona o il tracker, non un agente |
| `task_not_approved` | `state` | disponibilità | Gli stati accettati | Nessuno | Il task non è `approved` o `implementing` |
| `plan_not_approved` | `state` | disponibilità | Gli stati accettati | Nessuno | L'epic o la milestone del task non è `approved` o `implementing` |
| `specification_not_approved` | `state` | disponibilità | Gli stati accettati | Nessuno | Una specifica citata dal task non è `approved`, `implementing` o `done` |
| `dependency_not_done` | `state` | disponibilità | `done` | Nessuno | Un task da cui la issue dipende non è `done` |
| `dispatch_open` | `state` | rifiuto | Nessuno | Il dispatch aperto, un `DispatchRef` | Un dispatch è richiesto mentre ne è aperto uno |
| `verifier_not_independent` | `conflict` | rifiuto | Nessuno; il passo eseguito dal verificatore in `pointers` | Nessuno | L'agente incaricato di controllare un lavoro è un agente che ha svolto quel lavoro |
| `lens_not_expected` | `state` | rifiuto | La lente attesa come successiva | Nessuno | Un dispatch di `review` per una lente diversa da quella attesa come successiva |
| `head_not_observed` | `state` | rifiuto | `verified_head`, i cui percorsi modificati non sono ancora registrati | Nessuno | Un dispatch di `review` prima che i percorsi modificati alla head verificata siano registrati |
| `handover_budget` | `length` (SPEC-0003 R12) | rifiuto | Nessuno; il budget in `message` | La dimensione misurata, in token di dimensione, un intero | Un passaggio di mano più grande del suo budget |
| `handover_input` | Definito da SPEC-0001 (R22) | rifiuto | Come lo fornisce SPEC-0001 | Nessuno | Un passaggio di mano non valido (S2, S5), o nessuno quando la sessione che termina detiene un checkout (S3) |
| `input_class` | `missing`, `unknown_field` | rifiuto | Il campo che la classe richiede (`dispatch` o `external_id`); nessuno per `unknown_field` | Nessuno | Un risultato senza `dispatch` o un'osservazione senza `external_id` (`missing`), o un input con un campo che la sua classe vieta (`unknown_field`) |
| `revision_stale` | `stale` | rifiuto | La revisione corrente | Nessuno | Un comando la cui revisione attesa non è più attuale |
| `budget_exhausted` | `range` | disponibilità, rifiuto | Nessuno | Nessuno | Un ambito di budget della issue, o del brief per un passo di progetto, è esaurito |
| `area_paths_overlap` | `conflict` | rifiuto | Nessuno; le aree sovrapposte in `pointers` | Nessuno | Due aree di una policy hanno percorsi sovrapposti |
| `project_step_not_applicable` | `state` | rifiuto | Nessuno | Nessuno | Un passo di progetto che non si applica al suo oggetto |
| `no_active_sprint` | `state` | rifiuto | Nessuno | Nessuno | Un passo `reconcile` di una riconciliazione che non appartiene a nessuna milestone mentre nessuno sprint è attivo; non viene registrato nulla |
| `approvers_empty` | `missing` | rifiuto | Nessuno | Nessuno | Una configurazione senza approvatori |
| `approver_duplicate` | `duplicate` | rifiuto | Nessuno; l'handle ripetuto in `pointers` | Nessuno | Un elenco di approvatori che contiene due volte lo stesso handle |
| `budget_missing` | `missing` | rifiuto | Le chiavi di budget non fornite | Nessuno | Una configurazione senza uno dei suoi budget di token |
| `limit_range` | `range` | rifiuto | Nessuno; il minimo in `message` | Il valore fornito, un intero | Un limite o un budget sotto il suo minimo |
| `project_name_invalid` | `missing`, `syntax` | rifiuto | Nessuno; per `syntax`, lo slug che il produttore dà per il nome in `fix`, omesso quando è il ripiego `work` | Nessuno | Il nome del progetto è assente, o non è uno slug da una a cinque parole |
| `policy_entry_duplicate` | `duplicate` | rifiuto | Nessuno; la prima voce della chiave in `pointers` | Nessuno | Una lista della policy, un insieme, che contiene due volte la stessa voce: due aree con lo stesso nome, lo stesso percorso due volte in un'area, due salti dello stesso tier, lo stesso passo due volte in un salto, due override dello stesso tipo, o lo stesso tier o la stessa categoria due volte in un override, o lo stesso percorso, controllo, scope o tipo due volte; segnalato alla voce successiva. Lo riporta anche `wayloop validate`, per le liste `types`, `scopes` e `areas` della policy che legge, del progetto o del suo input ([validate](validate.md#la-policy-del-progetto)) |
| `policy_override_member_unexpected` | `conflict` | rifiuto | Nessuno; il `kind` della voce in `pointers` | Nessuno | Una voce di `waived_gates` o `kept_gates` che indica `tiers` per un tipo diverso da `merge`, o `categories` per un tipo diverso da `question`; segnalato al membro, e la voce non riceve altri errori |
| `policy_skip_not_allowed` | `enum` | rifiuto | `counter_review` | Nessuno | Una policy che salta un passo diverso da `counter_review` |
| `policy_types_empty` | `missing` | rifiuto | Nessuno | Nessuno | Una policy i cui `types` non contengono alcun tipo di commit e di branch; lo riporta anche `wayloop validate`, per la policy che legge |
| `policy_waiver_not_allowed` | `enum` | rifiuto | Finché è abilitato solo il profilo `supervised` (SPEC-0002 R65): `small` per un tier di `merge`, `merge` per un altro tipo; per un profilo, i profili abilitati | Nessuno | Una policy che rinuncia a una classe di gate, o nomina un profilo, che i profili abilitati non consentono |
| `policy_floor_not_waivable` | `enum`, `missing` | rifiuto | Per una voce di `waived_gates` (`enum`): i tipi, o le categorie di `question`, a cui si può rinunciare e che sono abilitati, un elenco che può essere vuoto; per `security_sensitive_paths` (`missing`): `wayloop.toml` | Nessuno | Una policy che toglie una protezione del livello minimo |
| `policy_override_conflict` | `conflict` | rifiuto | Nessuno; le due voci in `pointers` | Nessuno | Una classe di gate a cui `waived_gates` rinuncia e che `kept_gates` mantiene |
| `policy_merge_gates_unordered` | `conflict` | rifiuto | Nessuno; le voci di `waived_gates` e `kept_gates` che nominano un tier di `merge`, in `pointers` | Nessuno | Il merge di un tier è un gate di persona mentre si rinuncia al merge di un tier superiore |

Lo scrittore del ledger (`wayloop-runtime`, SPEC-0003 sezione One writer and concurrency) usa
questi codici. Nessuno è portato da un evento e nessuno porta `found`. I quattro codici con
exit code 3 formano, con `input_unreadable`, l'unica tabella degli errori dell'ambiente
dell'envelope (`ENVIRONMENT` in `wayloop-schemas`): hanno exit code 3 ovunque siano
segnalati, il comando si è fermato fuori dalla sua decisione, e nulla di ciò che non è stato
svuotato su disco viene registrato.

| Codice | Motivo | Gravità | Exit code | Significato |
| --- | --- | --- | --- | --- |
| `ledger_missing` | `missing` | rifiuto | 3 | Non esiste un ledger sotto `<git common dir>/wayloop/`; non viene creato nulla (SPEC-0003 R63) |
| `ledger_locked` | `state` | rifiuto | 3 | Un altro scrittore ha tenuto il lock del ledger più a lungo di `lock_timeout_seconds` (R18) |
| `storage_failed` | `state` | rifiuto | 3 | Il file system ha rifiutato un'operazione dello storage del ledger (lock, elenco, lettura, creazione, aggiunta, svuotamento su disco, troncamento o rinomina), indicata in `message` con il suo file; un comando rimandato dopo aver rimosso la causa viene registrato una volta sola (R62; #50, deciso dal maintainer il 2026-12-20); anche un'operazione su un file della struttura che `wayloop init` scrive, indicato in `message` con il suo percorso ([wayloop init](init.md)) |
| `clock_behind` | `range` | rifiuto | 3 | L'ora data allo scrittore è precedente all'ultimo evento di più del lease di una sessione, 120 minuti prima del primo `limits_set` (R27) |
| `ledger_torn_tail` | `syntax` | avviso | Nessuno | L'ultima riga del ledger non aveva il line feed: i suoi byte sono conservati in `quarantine/torn-<seq>-<sha256>.bin` e `torn_tail_discarded` li registra (R20) |
| `projection_mismatch` | `conflict` | avviso | Nessuno | La proiezione `state.yaml` era diversa dalla proiezione dello stato quando è stato aggiunto un evento, come dopo una modifica a mano o una scrittura interrotta: viene riscritta dal ledger. Uno `state.yaml` mancante viene riscritto senza l'avviso (R25) |
| `projection_not_current` | `state` | avviso | Nessuno | Gli eventi della scrittura sono registrati, ma lo storage ha rifiutato di riscrivere `state.yaml`, indicato in `message` con l'operazione: il comando riesce, perché il ledger è la fonte di verità. Il messaggio dice se il file è la proiezione precedente, o contiene quella nuova non ancora scritta su disco quando è fallito solo lo svuotamento della sua cartella. La prossima aggiunta ricostruisce il file e segnala `projection_mismatch` solo quando il file conservato differisce dalla proiezione dello stato (R25) |

Quando il loader del ledger si ferma su un ledger rotto o non supportato, ogni codice che
segnala ha exit code 3: `ledger_line_malformed`, `ledger_hash_mismatch`,
`ledger_sequence_gap`, `ledger_chain_broken`, `ledger_genesis`, `ledger_time_order`,
`ledger_format_unknown`, `event_kind_unknown`, `event_version_unknown` ed `event_schema`
(SPEC-0003 sezione Integrity, R22, R23). Ognuno di questi errori porta in `source` la riga del
ledger su cui il loader si è fermato, e un rifiuto i cui errori hanno tutti un codice con exit
code 3 o un `source` di tipo `ledger` esce con 3, quindi l'exit code si legge dal solo envelope,
su ogni canale. Un codice mantiene un solo significato: `event_schema` segnalato per un evento
dato nell'input di un comando non ha questa sorgente e mantiene exit code 1 (SPEC-0004 R23, R40
classe 7). `wayloop init` su un ledger che esiste e
non si carica è il primo comando che li segnala.

Due codici delle checklist sono definiti con questi contratti ma non sono portati da un evento:
`verify_checks_empty` rifiuta una policy il cui `verify_checks` è assente o vuoto, con il motivo
`missing`; `entry_checklist_incomplete` è riportato, con il motivo `missing`, per una issue non
pronta perché alla sua checklist di ingresso mancano `requirements`, `coverage_planned` o
`depends_on`, i membri mancanti in `expected`. Nessuno dei due porta `found`.

Che cosa registra ciascun evento di un errore:

- `result_rejected` elenca i primi 20 errori di un risultato rifiutato, ciascuno con il suo
  `code`, il `pointer` (nell'output dell'esecutore) e la `reason`, e con `pointers`, `expected` e
  `found` quando l'errore li fornisce. Ogni voce è costruita da un errore del report degli errori,
  quindi ogni membro mantiene il significato che ha lì: `pointers` gli altri valori coinvolti nello
  stesso output, al massimo 64, come ogni obiezione senza decisione di `objection_unruled`,
  `expected` i valori accettati in `pointer`, `found` il valore trovato dalla condizione, nella
  forma data dalla riga del suo codice. Un membro che l'errore non fornisce è omesso.
  `errors_omitted` conta gli errori non elencati.
- `input_ignored` registra il `code`, il `pointer` nell'osservazione quando il motivo è uno dei
  suoi membri, ed `expected` quando il codice fornisce i valori accettati lì, come indica la
  colonna `expected` sopra. Non registra `found`.

Il risultato del passo `pull_request` richiede la sua head, `head_sha`, nel suo contratto
`schemas/results/pull_request/`: un risultato senza di essa non è valido rispetto allo schema del
suo passo.

## Codici del canale

Ogni comando è controllato in un solo ordine, e ogni classe di controlli ferma il comando, così
che nessuna classe successiva venga eseguita (SPEC-0004 R40): la versione del comando richiesta
dal contesto, i livelli della configurazione, un comando che solo una persona può eseguire, la
modalità di sola lettura, la lettura dell'input e i suoi limiti, poi lo schema di input e le
regole del comando. Una versione rifiutata è l'unica eccezione: il suo report elenca anche gli
errori di lettura del testo dell'input con il codice `command_input`, come `syntax` per un testo
che non è JSON. Un comando rifiutato prima che il suo input sia letto ha l'hash dell'input di
nessun byte.

| Codice | Motivo | Gravità | Puntatore | Significato |
| --- | --- | --- | --- | --- |
| `person_only` | `state` | errore | `""` | Un comando che solo una persona a un terminale interattivo può eseguire è stato inviato da un altro canale; la riga di comando è il terminale di una persona quando il suo standard input è un terminale; codice di uscita 1 |
| `read_only` | `state` | errore | `""` | È in vigore la modalità di sola lettura, impostata dal contesto del canale, altrimenti da `channel.read_only` della configurazione, e il comando modifica file, il tracker o il ledger; un comando che non modifica nulla viene eseguito come sempre; codice di uscita 1 |

## Codici della configurazione

`wayloop config show` risolve la configurazione dai suoi livelli: i flag, l'ambiente, il file
utente, il file di progetto `wayloop.toml` e i valori predefiniti (SPEC-0004 da R33 a R36). Gli
errori di un livello puntano nei livelli, come `/project/document/limit` o
`/environment/WAYLOOP_LIMITS_ATTEMPTS`; un errore del file di progetto porta `source` `{file:
"wayloop.toml", line}`, e un errore del file utente o dell'ambiente non porta `source`. Nessun
valore di una variabile o di un flag compare in alcun campo di un errore, `found` compreso: un
errore su `/environment/<name>` o `/flags/<i>/value` mantiene il suo puntatore ed `expected`, ha
un messaggio fisso e nessun `found` (#56, decided by the maintainer on 2026-12-20). Il nome di
ogni variabile del livello di ambiente inizia con `WAYLOOP_` (il formato con nome
`wayloop-variable`): un altro nome è rifiutato come input di `config show`, con `command_input`
e il motivo `syntax`. Un limite o un budget sotto il suo minimo è `limit_range`, come sopra. Un
minimo assoluto è controllato su ogni livello che fornisce un valore, anche se un livello
superiore lo sostituisce, così che un file revisionato dia lo stesso risultato su ogni macchina;
il minimo di un budget del ledger che dipende da un altro budget è controllato sul valore in
vigore.

Un comando che rifiuta più tardi un valore in vigore punta allo stesso posto: `wayloop validate`
rifiuta una lista della policy del progetto con `policy_entry_duplicate` o `policy_types_empty`
in `/project/document/policy/...`, con `source`, oppure alla variabile o al flag che dà la
lista, senza `pointers` (SPEC-0001 R21). `wayloop init` scrive gli errori della configurazione
che registra dalla radice di un documento della configurazione, come `/policy/types`: la
chiave, non un membro del suo input.

| Codice | Motivo | Gravità | Puntatore | Significato |
| --- | --- | --- | --- | --- |
| `config_schema` | `syntax`, `duplicate`, `missing`, `unknown_field`, `type`, `enum`, `length`, `range` | errore | Il valore rifiutato | Un livello viola il suo schema: un file che non è stato analizzato (`syntax`, sulla voce, con la sua riga e ciò che il parser ha trovato, citato) o che supera un limite di dimensione (`length`, senza riga); una chiave `<name>_env` la cui variabile inizia con `WAYLOOP_` (`syntax`); un livello di ambiente o di flag oltre 8 MiB di byte contati (`length`, su `/environment` o `/flags`); una sezione, una chiave o una chiave di flag sconosciuta (`unknown_field`, il nome più vicino in `fix`); un valore di un altro tipo, compresi una data o un'ora TOML e un valore senza forma JSON, o un testo che non si legge come il tipo della sua chiave (`type`); un budget di output sotto 256 token di dimensione (`range`); una chiave data due volte nei flag (`duplicate`, sulla chiave della seconda) |
| `config_not_personal` | `conflict` | errore | La chiave | Il file utente imposta una chiave del progetto, alla radice o in una sezione; nessun `fix` |
| `config_variable_unknown` | `unknown_field` | avviso | `/environment/<name>` | Una variabile che inizia con `WAYLOOP_` non nomina alcuna chiave; `fix` è il nome più vicino, e il valore non è mai citato |
| `user_config_absent` | `missing` | avviso | `/user` | Il canale non ha trovato un posto per il file utente e ha passato il livello utente come assente; il messaggio nomina le variabili mancanti |
| `user_config_ignored` | Il motivo del primo errore del file utente | avviso | `/user` | `version`, `steps` o `validate` sono stati eseguiti senza il file utente, che è stato rifiutato; `found` è il numero di errori che il file dà, compresi quelli oltre l'elenco di un report; nessun valore è citato. `config show` restituisce quegli errori |
| `input_unreadable` | `state` | errore | `/project`, `/user` o `/environment` | Un file di configurazione è stato trovato e non aperto: un collegamento simbolico al posto di `wayloop.toml`, qualcosa che non è un file regolare, o un file che la piattaforma ha rifiutato, con il percorso solo sullo standard error; oppure una variabile della configurazione non è testo Unicode, nominata nel messaggio, senza mai mostrarne il valore; codice di uscita 3 |
