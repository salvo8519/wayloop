---
source: reference/errors.md
source_hash: 2a12e400e80e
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
