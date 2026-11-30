---
source: reference/errors.md
source_hash: cc3bed7bdc4a
---
# Codici di errore degli eventi del ledger

Alcuni codici del report degli errori dell'[ADR 0009](https://salvo8519.github.io/wayloop/project/adr/0009-contract-guidelines/)
(C3) sono portati da un evento del ledger anziché dall'envelope di un comando: un risultato o
un'osservazione che il motore non rifiuta viene registrato, con il suo codice, da
`result_rejected` o `input_ignored`. I codici qui sotto sono definiti con i contratti degli eventi
(`wayloop-schemas`), ciascuno con un solo significato e, quando ce l'ha, l'unica forma del suo
membro `found`. I codici di `wayloop validate` sono nella sua pagina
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
