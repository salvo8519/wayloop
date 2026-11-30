---
source: reference/errors.md
source_hash: 638ca0f0e4c9
---
# Codici di errore degli eventi del ledger

Alcuni codici del report degli errori dell'[ADR 0009](https://salvo8519.github.io/wayloop/project/adr/0009-contract-guidelines/)
(C3) sono portati da un evento del ledger anziché dall'envelope di un comando: un risultato o
un'osservazione che il motore non rifiuta viene registrato, con il suo codice, da
`result_rejected` o `input_ignored`. I codici qui sotto sono definiti con i contratti degli eventi
(`wayloop-schemas`) o con le guardie della macchina a stati (`wayloop-core`, SPEC-0002 sezione
Errors), ciascuno con un solo significato e, quando ce l'ha, l'unica forma del suo membro `found`. I codici di `wayloop validate` sono nella sua pagina
([wayloop validate](validate.md#errori)).

| Codice | Motivo | Registrato da | `expected` | `found` | Significato |
| --- | --- | --- | --- | --- | --- |
| `result_head_mismatch` | `state` | `result_rejected` | Nessuno per il risultato di `verify`; per il risultato di `pull_request`, la head che `verify` ha verificato | La head nominata dal risultato: il nome completo di un commit, 40 o 64 cifre esadecimali minuscole, e nessun'altra forma | Un risultato nomina una head diversa da quella che il suo passo deve controllare o produrre: `verify` nomina una head che la pull request ha lasciato, oppure la head registrata mentre un controllo obbligatorio fallito chiede una nuova head (`head_pending`, SPEC-0002 Q23); `pull_request` nomina una head diversa dalla head verificata mentre la pull request non si è mossa dopo `verify` |
| `head_unchanged` | `state` | `input_ignored` | La head registrata | Nessuno | Un `pull_request_synchronized` nomina la head già registrata per la pull request; nient'altro cambia |
| `checklist_items_unchecked` | `missing` | `result_rejected` | Le voci della fase non spuntate | Nessuno | Un risultato porterebbe l'issue fuori da una fase del ciclo mentre una voce di quella fase non è spuntata |
| `checklist_confirmation_missing` | `missing` | `result_rejected` | Le voci in attesa del dispatch di `review` a cui il risultato non risponde | Nessuno | Un risultato di un dispatch di `review` non risponde, `confirmed` o `refuted`, a ogni voce in attesa della sua conferma |
| `checklist_item_invalid` | `enum`, `missing`, `requires`, `state` | `result_rejected` | Per `enum`, le fasi che il passo può dichiarare (vuoto per una lente di `review`); nessuno per gli altri motivi | Nessuno | Una voce della parte checklist di un risultato che le regole delle checklist non ammettono, al pointer della voce: `enum`, una voce di una fase che il passo non può dichiarare; `missing`, una voce di `exploration` o `analysis_and_planning` dichiarata senza la sua spunta; `requires`, un target che il task o la policy non ammettono; `state`, una risposta a una voce non in attesa, o una confutazione non accettata |
| `checks_incomplete` | `missing` | `result_rejected` | I controlli di `verify_checks` e le voci confermate da `verify` che il risultato non riporta | Nessuno | Un risultato riuscito di `verify` non riporta ogni controllo che `verify` esegue e ogni voce che conferma |
| `question_below_threshold` | `range` | `result_rejected` | Nessuno | I `redo_turns` dati dalla domanda, un intero | Una domanda delle categorie `decision` e `methodology_choice` dichiara meno `redo_turns` di `limits.question_min_redo_turns` |
| `question_limit` | `range` | `result_rejected` | Nessuno | Il numero di domande delle categorie `decision` e `methodology_choice` registrate per l'issue, un intero | Viene posta un'ulteriore domanda di quelle categorie quando ne sono già registrate `limits.questions_per_issue` per l'issue |
| `context_not_fresh` | `conflict` | `result_rejected` | Nessuno | Nessuno | Il contesto che un risultato nomina non è il dispatch a cui risponde |
| `result_kind_mismatch` | `enum` | `result_rejected` | I tipi e gli esiti di risultato che il passo del dispatch accetta | Nessuno | Un risultato di un tipo o di un esito che il passo del suo dispatch non accetta |
| `result_schema` | I motivi dell'interprete degli schemi: `missing`, `unknown_field`, `type`, `enum`, `length`, `range`, `syntax`, `requires` | `result_rejected` | Come li fornisce l'interprete degli schemi | Nessuno | Un risultato non valido rispetto allo schema del suo passo |
| `checkout_mismatch` | `conflict` | `result_rejected` | I nomi del branch e del worktree del checkout | Nessuno | Il risultato di `claim` nomina un branch o un worktree diversi da quelli che il motore ha derivato per il checkout |
| `checklist_incomplete` | `missing` | `result_rejected` | I requisiti che la checklist non nomina | Nessuno | Il risultato di `checklist` non nomina ogni requisito citato dal task |
| `objection_unruled` | `missing` | `result_rejected` | Le obiezioni senza decisione | Nessuno | Il risultato di `counter_review` lascia un'obiezione senza decisione |
| `vote_missing` | `missing` | `result_rejected` | Le unità di copertura senza voto | Nessuno | Il risultato di una lente di `review` non dà un voto per ogni unità di copertura |
| `question_invalid` | `missing` | `result_rejected` | I membri mancanti della domanda | Nessuno | Una domanda senza il suo contesto, le sue opzioni con il loro costo o la sua raccomandazione |
| `verdict_commit_stale` | Definito da SPEC-0003 (R17) | `result_rejected` | Come lo fornisce SPEC-0003 | Nessuno | La prova di un verdetto è stata prodotta su un commit diverso dalla head che giudica |
| `verdict_tree_dirty` | Definito da SPEC-0003 (R17) | `result_rejected` | Come lo fornisce SPEC-0003 | Nessuno | La prova di un verdetto è stata prodotta su un working tree con modifiche non committate |
| `actor_not_authorised` | `requires` | `input_ignored` | Nessuno | Nessuno | Un'approvazione, una risposta, una review o una richiesta di una persona che non è un approvatore registrato |
| `option_unknown` | `enum` | `input_ignored` | `retry`, `stop` per `repeated_failure`; `proceed`, `rebuild` e, finché l'issue non ha una pull request, `wait` per `lane_overlap` | Nessuno | Una risposta che non è una delle opzioni fisse della sua domanda |
| `subject_invalid` | `requires` | `input_ignored` | Nessuno | Nessuno | L'approvazione di un gate il cui oggetto non è valido; il primo errore dell'oggetto in `message` |
| `question_unanswered` | `requires` | `input_ignored` | Nessuno | Nessuno | L'approvazione di un verbale del comitato con una domanda senza risposta |
| `checks_not_green` | `requires` | `input_ignored` | Nessuno | Nessuno | L'approvazione di un gate di merge mentre i controlli richiesti non sono tutti `success` alla head registrata |
| `plan_changed` | `requires` | `input_ignored` | Nessuno | Nessuno | L'approvazione di una modifica della roadmap che non si applica più al piano corrente |
| `proposal_hash_mismatch` | `conflict` | `input_ignored` | Lo SHA-256 della proposta del gate | Nessuno | Il contenuto che un'approvazione porta non corrisponde alla proposta del suo gate |
| `configuration_unchanged` | `requires` | `input_ignored` | Nessuno | Nessuno | L'approvazione di un gate di configurazione la cui proposta non differisce più dalla configurazione registrata |
| `transition_refused` | Definito da SPEC-0001 (R13) | `input_ignored` | Come lo fornisce SPEC-0001 | Nessuno | Un cambio di stato che una persona chiede e che il tipo di artefatto non consente |
| `head_stale` | `stale` | `input_ignored` | La head registrata | Nessuno | Un'esecuzione dei controlli o una review nomina una head che la pull request aveva in precedenza; le conclusioni di un'esecuzione dei controlli sono conservate a quella head |
| `no_effect` | `state` | `input_ignored` | Nessuno | Nessuno | Un'osservazione che non cambia nulla |

Due codici delle checklist sono definiti con questi contratti ma non sono portati da un evento:
`verify_checks_empty` rifiuta una policy il cui `verify_checks` è assente o vuoto, con il motivo
`missing`; `entry_checklist_incomplete` è riportato, con il motivo `missing`, per una issue non
pronta perché alla sua checklist di ingresso mancano `requirements`, `coverage_planned` o
`depends_on`, i membri mancanti in `expected`. Nessuno dei due porta `found`.

Che cosa registra ciascun evento di un errore:

- `result_rejected` elenca i primi 20 errori di un risultato rifiutato, ciascuno con il suo
  `code`, il `pointer` (nell'output dell'esecutore) e la `reason`, e con `expected` e `found`
  quando l'errore li fornisce. Ogni voce è costruita da un errore del report degli errori, quindi
  ogni membro mantiene il significato che ha lì: `expected` i valori accettati in `pointer`,
  `found` il valore trovato dalla condizione, nella forma data dalla riga del suo codice. Un
  membro che l'errore non fornisce è omesso. `errors_omitted` conta gli errori non elencati.
- `input_ignored` registra il `code`, il `pointer` nell'osservazione quando il motivo è uno dei
  suoi membri, ed `expected` quando il codice fornisce i valori accettati lì, come indica la
  colonna `expected` sopra. Non registra `found`.

Il risultato del passo `pull_request` richiede la sua head, `head_sha`, nel suo contratto
`schemas/results/pull_request/`: un risultato senza di essa non è valido rispetto allo schema del
suo passo.
