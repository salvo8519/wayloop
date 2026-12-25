---
source: concepts/artifacts.md
source_hash: 14ea11613241
---
# Artefatti

Un artefatto è un'unità del piano o del progetto tecnico di un progetto, scritta in una
struttura fissa: un brief, un verbale del comitato, una issue di gate, una milestone, una epic,
una user story, una specifica viva, una modifica a delta, un task o un record di passaggio di
mano. Ognuno ha un tipo, un identificativo stabile, uno stato e collegamenti agli artefatti da
cui dipende. Poiché la struttura è fissa, una persona revisiona il contenuto e non la
formattazione, e l'output di un agente viene accettato o rifiutato con un motivo preciso.

!!! note "Stato"
    Questa pagina descrive il modello degli artefatti della
    [SPEC-0001](https://github.com/salvo8519/wayloop/blob/main/specs/0001-artifact-model/spec.md).
    Oggi [`wayloop validate`](../reference/validate.md) controlla ogni tipo del modello, e
    questo repository lo esegue in CI sui propri artefatti.
    [`wayloop init`](../reference/init.md) crea le cartelle degli artefatti di un progetto.
    Il motore non assegna ancora gli identificativi e non registra le approvazioni: gli autori
    scrivono da sé identificativi e stati. Ciò che viene dopo è nella
    [roadmap](https://salvo8519.github.io/wayloop/project/roadmap/).

## I tipi di artefatto e come si collegano

I tipi seguono il percorso del loop dall'idea al codice unito: un brief enuncia l'idea, il
comitato di esperti risponde, una persona approva entrambi su una issue di gate, la roadmap
scompone il lavoro in milestone, epic, user story e task, e le specifiche enunciano le regole
che il codice deve rispettare.

| Tipo | Cosa contiene | Identificativo | Collegamenti obbligatori |
| --- | --- | --- | --- |
| Brief | Un'idea o un perimetro di lavoro: problema, obiettivi, utenti, cosa è dentro e fuori dal perimetro, domande aperte | `BRIEF-0001` | Nessuno |
| Verbale del comitato | La risposta del comitato di esperti a un brief: decisioni, alternative scartate, dissensi, rischi, domande per il maintainer | `COUNCIL-0001` | Il suo brief |
| Issue di gate | La issue del tracker su cui una persona approva un brief o un verbale del comitato | `GATE-0001` | Il suo oggetto, il brief o il verbale del comitato |
| Milestone | Un gate di rilascio: la condizione osservabile che la chiude, e una data di scadenza facoltativa | `M0`, `M12` | Nessuno; facoltativamente il verbale del comitato da cui deriva |
| Epic | Un risultato dentro una milestone, in un'area del progetto | `EPIC-0003` | La sua milestone |
| User story | Un bisogno scritto come "in quanto, voglio, così che", con criteri di accettazione | `STORY-0042` | La sua epic e la sua milestone; da `approved` in poi, almeno una specifica |
| Specifica viva | Le regole di una capacità: requisiti numerati e criteri di accettazione | `SPEC-0003` | Ogni criterio di accettazione nomina un requisito attivo della stessa specifica |
| Modifica a delta | Una modifica revisionabile di una specifica viva: requisiti aggiunti, modificati, rimossi o rinominati | `CHANGE-0012` | La sua specifica e i requisiti che modifica |
| Task | Un'unità di lavoro chiusa da una pull request, con la sua tecnica di verifica | `TASK-0107` | La sua epic e la sua milestone; ogni specifica e ogni requisito che cita |
| Record di passaggio di mano | Ciò che una sessione lascia alla successiva: passo raggiunto, lavoro rimasto, domande, decisioni, passo successivo | `HANDOVER-12-3` | La sua issue; il suo task, quando ne nomina uno |

Due regole mantengono coerente la gerarchia (SPEC-0001 R9, R15):

- Un task o una user story appartiene alla milestone della sua epic. Un task la cui milestone
  differisce da quella della sua epic viene rifiutato, e l'errore nomina entrambi i valori.
- Un task nomina la sua epic e la sua milestone, e ogni requisito che cita esiste, come in
  `SPEC-0003` con `R2` e `R4`.

I collegamenti si risolvono per identificativo, mai per percorso: una specifica spostata in
un'altra cartella e rinominata viene comunque trovata (SPEC-0001 R2). Un collegamento a un
artefatto sostituito viene rifiutato finché l'artefatto che lo contiene è ancora aperto, e
l'errore offre come correzione l'artefatto che lo sostituisce (SPEC-0001 R4).

## Dove vivono gli artefatti

Il piano vive nell'issue tracker e le specifiche nel repository
([Lo stato nel tracker](state-in-the-tracker.md)).

| Tipo | Posizione |
| --- | --- |
| Brief | `plan/briefs/BRIEF-<seq>.yaml`, discusso sulla sua issue di gate |
| Verbale del comitato | `plan/council/COUNCIL-<seq>.yaml`, discusso sulla sua issue di gate |
| Issue di gate, epic, user story, task | Una issue del tracker con un blocco strutturato nel corpo; user story e task sono sotto-issue della loro epic |
| Milestone | Una milestone del tracker con un blocco strutturato nella descrizione |
| Specifica viva | `specs/<NNNN>-<capability>/spec.md` |
| Modifica a delta | Una cartella della modifica nel repository, revisionata con il codice |
| Record di passaggio di mano | Un file di runtime del motore, pubblicato come commento sulla sua issue |

Una milestone, una epic, una user story o un task proposti prima che esista la loro voce nel
tracker sono un file `plan/items/<id>.yaml`, controllato dallo stesso schema della forma nel
tracker. Un progetto che tiene il piano in `roadmap/roadmap.yaml`, come questo repository, vi
elenca le sue milestone: `wayloop validate` legge l'identificativo di ogni milestone di quel
file, così un collegamento a essa si risolve (SPEC-0001 R27).

## Due forme, un modello

Brief, verbali del comitato e voci del piano sono file YAML nella forma del modello. Una
specifica viva è in Markdown, scritta dal modello `specs/_templates/spec.md`: la riga del
titolo, la tabella di intestazione e le sezioni vengono lette nello stesso modello prima del
controllo (SPEC-0001 R12). Per esempio, la riga di intestazione `Milestone` con
`M0 · Foundations` dà la milestone `M0`, e la voce `- **R2**: <text>` sotto
`## Requirements (EARS)` dà il requisito `R2`.

La prosa è scritta nella lingua del progetto. Identificativi, chiavi, valori, titoli delle
sezioni Markdown e parole di stato restano in inglese (SPEC-0001 R6): una user story con la
prosa in italiano passa, una user story con la chiave `titolo` al posto di `title` viene
rifiutata con la correzione `title`. Un'intestazione Markdown scrive lo stato con l'iniziale
maiuscola (`Draft`); il modello lo tiene in minuscolo (`draft`).

## Identificativi

Un identificativo è un prefisso di tipo e un numero di sequenza, unico per tipo all'interno di
un progetto (SPEC-0001 R2, R14).

- La sequenza ha quattro cifre, con zeri iniziali, fino a `9999`, poi il numero senza zeri:
  `TASK-0107`, `TASK-10000`. `TASK-107` e `TASK-00107` vengono rifiutati.
- Le milestone sono numerate da `M0`, senza zeri iniziali. Il numero registra l'ordine di
  creazione, non l'ordine di consegna: una milestone spostata nel piano mantiene il suo numero.
- Un identificativo è indipendente dal nome del file, dal percorso e dal titolo, e non viene mai
  riusato, anche dopo che il suo artefatto è stato sostituito o cancellato. Un nome di file
  diverso dall'`id` che contiene dà un avviso.
- Le parti di un artefatto si citano dopo il suo identificativo: un requisito `SPEC-0003 R2`, un
  criterio di accettazione `STORY-0042 AC2`, una decisione `COUNCIL-0001 D3`, una domanda
  `COUNCIL-0001 Q1`. I numeri delle parti non hanno zeri iniziali e non vengono mai riusati
  all'interno del loro artefatto.
- Una voce del tracker porta anche il suo numero nel tracker, una volta creata.
  L'identificativo è la sua identità; il numero nel tracker, come `#269`, è ciò che citano
  branch, commit e pull request.

La regola di assegnazione del modello dà a un nuovo artefatto la sequenza più alta del suo tipo
trovata sul branch predefinito e nel tracker, più uno, compresi gli artefatti sostituiti e
rimossi (SPEC-0001 R23). Due branch possono comunque scegliere lo stesso identificativo:
`wayloop validate` rifiuta entrambi gli artefatti che lo portano, ogni errore indicando l'altro,
e il branch non ancora unito prende un nuovo identificativo prima del merge.

## Stati e chi li cambia

Un artefatto passa per gli stati da `draft` a uno dei due stati terminali, `done` o
`superseded`. Un artefatto in uno stato terminale non viene più modificato.

| Stato | Significato |
| --- | --- |
| `draft` | Scritto, non ancora approvato |
| `approved` | Approvato da una persona, o in base a una deroga della policy del progetto; il lavoro può iniziare |
| `surveyed` | Una specifica viva scritta dal rilievo di un progetto esistente, prima dell'approvazione |
| `implementing` | Il lavoro è iniziato, per esempio è stato preso in carico il suo primo task |
| `done` | Consegnato; terminale |
| `superseded` | Sostituito dagli artefatti elencati nel suo `superseded_by`; terminale |

Ogni tipo ne usa solo alcuni:

| Tipo | Stati | Stato iniziale |
| --- | --- | --- |
| Brief, verbale del comitato | `draft`, `approved`, `superseded` | `draft` |
| Issue di gate | `draft`, `done`, `superseded` | `draft` |
| Milestone, epic, user story, task, modifica a delta | `draft`, `approved`, `implementing`, `done`, `superseded` | `draft` |
| Specifica viva | tutti e sei | `draft`, oppure `surveyed` quando è scritta dal rilievo |
| Record di passaggio di mano | nessuno: un record non viene mai modificato | nessuno |

Ogni transizione nomina chi può compierla (SPEC-0001, Statuses and transitions):

| Tipo | Transizioni compiute da una persona | Transizioni compiute dal motore |
| --- | --- | --- |
| Brief, verbale del comitato | Da `draft` ad `approved`, sulla issue di gate; verso `superseded` | Nessuna |
| Issue di gate | Da `draft` a `done`, l'approvazione; da `draft` a `superseded`, anche quando una persona rifiuta il gate | Da `draft` a `superseded` quando il suo oggetto è sostituito |
| Milestone | Da `draft` ad `approved`, l'approvazione della roadmap; da `implementing` a `done`, il gate raggiunto; verso `superseded` | Da `approved` a `implementing`, quando viene preso in carico il primo task |
| Epic | Da `draft` ad `approved`; verso `superseded` | Da `approved` a `implementing`; da `implementing` a `done`, quando ogni task è fatto o sostituito e almeno uno è fatto |
| User story | Da `draft` ad `approved`; verso `superseded` | Da `approved` a `implementing`; da `implementing` a `done`, con la stessa regola sui task della user story |
| Specifica viva | Da `draft` o `surveyed` ad `approved`; da `implementing` a `done`; verso `superseded` | Da `approved` a `implementing`, quando viene preso in carico il primo task che la cita |
| Modifica a delta | Da `draft` ad `approved`; verso `superseded` | Da `approved` a `implementing`; da `implementing` a `done`, quando il delta è unito nella sua specifica |
| Task | Da `draft` ad `approved`; verso `superseded`, anche quando una persona approva la sua scomposizione in sotto-task | Da `approved` a `implementing`, la presa in carico; da `implementing` di nuovo ad `approved`, quando la presa in carico scade prima di una pull request; da `approved` o `implementing` a `done`, quando la pull request che lo chiude viene unita |

La transizione di una persona è un'approvazione: il loop non la compie da solo. L'unica
eccezione è un gate a cui la policy registrata del progetto deroga ([Gate](gates.md)): il motore
può allora compiere la transizione, e la registra come atto proprio, con il riferimento della
deroga, mai come atto di una persona. Il passaggio a `superseded` e il passaggio di una
milestone o di una specifica a `done` sono sempre atti di una persona.

Lo stato di un artefatto non è lo stato della sua issue. Un task in `implementing` può essere
preso in carico, bloccato o in revisione nel ciclo della sua issue; `blocked` non è mai uno
stato di un artefatto. Un task `done` la cui issue viene riaperta resta `done`: il lavoro
ulteriore è un nuovo task.

L'approvazione di un brief o di un verbale del comitato si dà sulla sua issue di gate. Nel
modello, l'approvazione è registrata come evento del [ledger](ledger.md), che fa fede sullo
stato; uno stato impostato a mano nel file, senza un'approvazione alle spalle, è un conflitto
(SPEC-0001 R17).

## Come `wayloop validate` controlla un progetto

[`wayloop validate`](../reference/validate.md) legge gli artefatti di un progetto,
`plan/briefs/`, `plan/council/`, `plan/items/` e `specs/`, e li controlla come un unico insieme.
Non modifica nulla. In un solo passaggio controlla:

- ogni artefatto rispetto allo schema del suo tipo e della sua versione: membri obbligatori,
  chiavi sconosciute, valori, lunghezze e formati;
- gli identificativi: la loro forma canonica, e che nessun identificativo sia portato da due
  artefatti;
- i collegamenti tra artefatti, la gerarchia di milestone ed epic, e le parti di ogni artefatto,
  come requisiti e criteri di accettazione;
- i titoli di epic e task, e le aree rispetto alla policy del progetto;
- ogni stato rispetto al suo stato sul branch predefinito, quando il comando ne trova uno: una
  modifica deve essere una transizione che il suo tipo consente, e un nuovo artefatto deve
  partire da uno stato iniziale. `validate` controlla la forma di una modifica, non chi l'ha
  fatta.

Un artefatto in uno stato terminale conserva la sua storia: un collegamento interrotto di un
task `done` è un avviso, non un errore (SPEC-0001 R3). L'elenco completo dei controlli, dei
codici di errore e dei motivi è nel
[riferimento del comando](../reference/validate.md#cosa-viene-controllato).

### Esempio

Un piccolo progetto con una milestone, una epic e un task, ognuno una voce del piano sotto
`plan/items/`. Il task nomina una epic che non esiste:

```yaml
# plan/items/TASK-0001.yaml
kind: task
schema_version: 1
id: TASK-0001
title: timesheet record appends one entry to the log
status: draft
epic: EPIC-0002
milestone: M1
verification: [tdd]
area: core
```

Eseguito dalla radice del progetto, `wayloop validate` esce con codice 1 e segnala il campo,
l'identificativo mancante e la riga del file:

```json
{"code": "link_missing", "message": "TASK-0001 links EPIC-0002, which no artifact of the set carries.", "pointer": "/epic", "reason": "missing", "source": {"file": "plan/items/TASK-0001.yaml", "line": 6}, "document": 2}
```

Con `epic: EPIC-0001`, la epic dell'insieme, il comando esce con codice 0 ed elenca i tre
artefatti con tipo, identificativo e stato. Il progetto non ha un file di policy, quindi si
applica la policy predefinita, e il risultato lo dichiara in `meta.defaults_applied`.
