---
source: reference/version.md
source_hash: 12b70f768327
---
# wayloop version e wayloop steps

`wayloop version` dà il nome e la versione del motore. `wayloop steps` dà i passi del ciclo di
un'issue, nel loro ordine. Nessuno dei due modifica qualcosa o legge altro che il suo input.
Ognuno stampa un envelope su una riga dello standard output, come ogni comando
([ADR 0009](https://salvo8519.github.io/wayloop/project/adr/0009-contract-guidelines/), C1).

Questa pagina descrive la versione 1 di entrambi i comandi, come costruiti dai sorgenti. I loro
contratti sono gli snapshot di schema `schemas/commands/version/v1.json` e
`schemas/commands/steps/v1.json` (input) e `schemas/commands/version/v1.output.json` e
`schemas/commands/steps/v1.output.json` (output), generati dai tipi di `wayloop-schemas`
(ADR 0030).

## Uso

```console
$ wayloop version [--input <file|->] [--command-version <n>]
$ wayloop --version
$ wayloop steps [--input <file|->] [--command-version <n>]
```

`wayloop --version` è lo stesso comando di `wayloop version`: stampa lo stesso envelope, byte per
byte, e accetta le stesse opzioni.

## Input

L'input di entrambi i comandi è l'oggetto vuoto, `{}`. È insieme il loro input più piccolo e il
più grande. Senza `--input`, la riga di comando invia `{}`. Un input con un membro è rifiutato
con il codice `command_input` e la ragione `unknown_field`, al puntatore del membro, con codice
di uscita 1, poiché ogni input è chiuso ([ADR 0009](https://salvo8519.github.io/wayloop/project/adr/0009-contract-guidelines/), C5).

## Dati

| Comando | Membro di `data` | Significato |
| --- | --- | --- |
| `version` | `name` | Il nome del motore, `wayloop` |
| `steps` | `issue_steps` | Ogni passo del ciclo di un'issue, una volta, nell'ordine del ciclo, da `claim` a `merge` |

La versione del motore non è in `data`: è `meta.engine_version`, che ogni envelope riporta. La
versione del comando eseguito è `meta.command_version`.

```console
$ wayloop version
{"command":"version","data":{"name":"wayloop"},"diagnostics":{"warnings":[],"not_done":[],"checks":[]},"meta":{"engine_version":"0.0.0","envelope_version":1,"command_version":1,"input_hash":"44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a","dry_run":false,"defaults_applied":[{"pointer":"","value":1,"reason":"current_command_version","message":"No version of the command was requested: version 1 runs."}]}}
$ wayloop steps
{"command":"steps","data":{"issue_steps":["claim","reanalysis","counter_review","checklist","build","verify","review","pull_request","merge"]},"diagnostics":{"warnings":[],"not_done":[],"checks":[]},"meta":{"engine_version":"0.0.0","envelope_version":1,"command_version":1,"input_hash":"44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a","dry_run":false,"defaults_applied":[{"pointer":"","value":1,"reason":"current_command_version","message":"No version of the command was requested: version 1 runs."}]}}
```

Gli identificativi dei passi sono valori `snake_case` del contratto, come ogni valore enumerato
dei contratti JSON ([ADR 0009](https://salvo8519.github.io/wayloop/project/adr/0009-contract-guidelines/), C4), e si scrivono allo stesso modo in ogni canale. Sono i
valori di `step` nel record e nell'input di passaggio di mano. I passi sono descritti in
[Il loop](../concepts/the-loop.md#il-ciclo-di-unissue).

Uno script che leggeva il JSON semplice che questi comandi stampavano prima di diventare comandi
del registro legge `data.name` e `meta.engine_version` di `version`, e `data.issue_steps` di
`steps`.

## Errori e codici di uscita

| Codice di uscita | Quando |
| --- | --- |
| 0 | L'envelope ha `data` |
| 1 | L'input ha un membro, oppure `--command-version` nomina una versione che il motore non esegue (`command_input`, ragione `enum`, le versioni note in `expected`) |
| 2 | La riga di comando non è compresa: un'opzione sconosciuta, un'opzione data due volte, un argomento dopo il comando (`usage`) |
| 3 | Il file di `--input` non si può leggere (`input_unreadable`), oppure lo standard output non si può scrivere |
| 5 | Il motore ha fallito (`internal_error`) |

I codici sono descritti in [wayloop validate](validate.md#errori).

## Registro

Ogni comando è definito una volta nel registro di `wayloop-schemas`, con il suo identificativo,
la sua versione, se legge il ledger, che cosa modifica, se esegue il loop, la sua lista
paginabile, la specifica che possiede i suoi dati, e se è riservato a una persona, idempotente o
distruttivo, e il suo stato. `version` e `steps` non leggono il ledger, non modificano nulla, non
eseguono il loop e non hanno una lista paginabile; i loro dati appartengono a SPEC-0004; sono
idempotenti, non distruttivi, non riservati a una persona, e nello stato `preview`.
