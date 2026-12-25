<!-- i18n source: README.md source_hash: ee3c1864a42d -->
<div align="center">

<a href="https://salvo8519.github.io/wayloop/it/">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/_shared/assets/brand/banner-dark.svg">
    <img alt="Wayloop. Spec-driven agentic loop." src="docs/_shared/assets/brand/banner-light.svg" width="100%">
  </picture>
</a>

[English](README.md) · **Italiano**

<h3>Lo spec-driven agentic loop per interi progetti software.</h3>

I tuoi agenti scrivono il codice. Wayloop guida il progetto intorno —<br/>
dall'idea al codice unito, dentro le tue issue, con l'autonomia che scegli.

[![CI](https://github.com/salvo8519/wayloop/actions/workflows/ci.yml/badge.svg)](https://github.com/salvo8519/wayloop/actions/workflows/ci.yml)
[![Docs](https://github.com/salvo8519/wayloop/actions/workflows/docs.yml/badge.svg)](https://salvo8519.github.io/wayloop/it/)
[![Status](https://img.shields.io/badge/status-pre--alpha-0B1F3A)](https://salvo8519.github.io/wayloop/project/roadmap/)
[![License](https://img.shields.io/badge/license-Apache--2.0-F59E0B)](LICENSE)

[![Rust core](https://img.shields.io/badge/core-Rust-12325C?logo=rust)](crates/wayloop-core)
[![Python SDK](https://img.shields.io/badge/SDK-Python%20%C2%B7%20planned-12325C?logo=python&logoColor=white)](https://salvo8519.github.io/wayloop/project/roadmap/)
[![TypeScript SDK](https://img.shields.io/badge/SDK-TypeScript%20%C2%B7%20planned-12325C?logo=typescript&logoColor=white)](https://salvo8519.github.io/wayloop/project/roadmap/)
[![MCP](https://img.shields.io/badge/MCP-planned-12325C)](https://salvo8519.github.io/wayloop/concepts/architecture/)
[![uv](https://img.shields.io/badge/built%20with-uv-12325C)](https://docs.astral.sh/uv/)

[![Spec-driven](https://img.shields.io/badge/development-spec--driven-0F766E)](https://salvo8519.github.io/wayloop/concepts/the-loop/)
[![Agentic loop](https://img.shields.io/badge/agentic%20loop-configurable%20autonomy-0F766E)](https://salvo8519.github.io/wayloop/concepts/gates/)
[![Docs EN IT](https://img.shields.io/badge/docs-English%20%C2%B7%20Italiano-0F766E)](https://salvo8519.github.io/wayloop/it/)

**[Documentazione](https://salvo8519.github.io/wayloop/it/)** ·
**[Come funziona il loop](https://salvo8519.github.io/wayloop/it/concepts/the-loop/)** ·
**[Architettura](https://salvo8519.github.io/wayloop/it/concepts/architecture/)** ·
**[Roadmap](https://salvo8519.github.io/wayloop/project/roadmap/)** ·
**[Contribuire](CONTRIBUTING.md)**

</div>

---

> Stato: pre-alpha, nessuna release ancora. Ciò che un utente può fare oggi è in
> [Cosa puoi fare oggi](#cosa-puoi-fare-oggi); l'ordine dei lavori è nella
> [roadmap](https://salvo8519.github.io/wayloop/project/roadmap/).

## Cosa fa Wayloop

Oggi gli agenti di programmazione scrivono software in fretta. Ciò che ancora va storto è il
lavoro intorno al codice: che cosa è stato chiesto, se è stato fatto davvero, chi approva che
cosa, che cosa è successo lungo il percorso.

Wayloop trasforma questo lavoro in un processo affidabile. Gli agenti scrivono il codice.
Wayloop è il motore che decide se il loro lavoro è accettato, quale passo viene dopo e quando
deve decidere una persona. Ogni decisione è registrata. Il piano vive nel tuo issue tracker, e
sei tu a scegliere quanto il loop può fare senza chiedere.

## Un'issue, dall'inizio al merge

1. **Assegnazione.** Il motore assegna l'issue a un solo agente, in una copia isolata del
   codice, così il suo lavoro non può interferire con nessun altro.
2. **Il completamento si verifica, non si dichiara.** Quando l'agente dice che il lavoro è
   finito, il motore non si fida della sua parola: decidono i controlli automatici e la
   checklist dell'issue.
3. **I fallimenti tornano indietro con una nota precisa.** Un controllo fallito rimanda il
   lavoro all'agente con ciò che è fallito e ciò che è passato. Se lo stesso fallimento si
   ripete, il motore chiede a una persona se riprovare o fermarsi.
4. **Revisione indipendente.** Un agente diverso rivede il lavoro. Se contesta un punto, si
   rifà solo quel punto, non tutto il lavoro.
5. **Le modifiche fatte fuori dal loop si ricontrollano.** Se qualcuno carica codice sul branch
   fuori dal loop, il lavoro torna alla verifica.
6. **Le modifiche sensibili richiedono una persona.** Attendono l'approvazione di una persona,
   e l'approvazione decade se il codice cambia dopo di essa.
7. **Ogni decisione è registrata** in un ledger (registro degli eventi) a cui si può solo
   aggiungere: ogni riscrittura successiva viene rilevata.

Questo ciclo è il progetto in costruzione. Il motore contiene già tutte le regole del ciclo in
un'unica tabella e ne applica circa la metà nel codice, coperte da test: tra queste i nuovi
tentativi, il codice caricato fuori dal loop e le approvazioni che decadono. Nessun agente
percorre ancora il ciclo: la prima esecuzione completa di un'issue è la milestone a cui punta
il lavoro adesso ([roadmap](https://salvo8519.github.io/wayloop/project/roadmap/)).

## Perché non bastano agenti con skill o un loop agentico

Agenti con skill, kit di specifiche e loop agentici fanno lavorare bene un singolo agente: gli
danno un metodo e lo tengono al lavoro finché raggiunge un obiettivo. Ma è l'agente stesso a
decidere se ha seguito il metodo, e le regole scritte come istruzioni possono essere saltate o
dimenticate.

Wayloop sposta le regole in un motore. L'agente fa il lavoro; il motore decide se il lavoro è
accettato, quale passo viene dopo e quando serve una persona. Wayloop non sostituisce agenti o
skill: usa quelli che scegli tu. Dentro un task, è l'agente a decidere come fare il lavoro. Tra
un task e l'altro, decide il motore.

Lo stesso motore è il punto in cui molti agenti si coordinano: un agente per issue, corsie di
lavoro che non si sovrappongono, ruoli separati per costruire e per rivedere, passaggi di mano
tra sessioni e budget di token. È la direzione del progetto, non una funzione già disponibile.

## Perché Wayloop

Due famiglie di strumenti affrontano ciascuna metà del problema.

- **Gli strumenti spec-driven** fissano l'intento prima del codice, ma si fermano al file del
  piano.
- **I loop agentici** tengono un agente al lavoro finché l'obiettivo è raggiunto, ma non
  conoscono il piano del progetto su cui lavorano.

Wayloop è progettato per unire le due cose alla scala di un intero progetto: un motore
deterministico guida il loop, il piano vive nel tuo issue tracker e un profilo di autonomia
decide dove le persone lo fermano. Il loop ha quattro movimenti: scomporre un'idea o un codice
esistente in milestone, epic, story, specifiche e issue; eseguire ogni issue con lo stesso
ciclo; riconciliare ogni evento in una proposta di modifica del piano; ripianificare dopo che
la modifica è approvata, da una persona o secondo la policy registrata. Il
progetto è descritto in
[Come funziona il loop](https://salvo8519.github.io/wayloop/it/concepts/the-loop/).

## Cosa puoi fare oggi

- **Preparare un progetto.** `wayloop init` scrive un file di configurazione guida; dopo che
  hai compilato approvatori, budget e controlli, crea le cartelle del piano, i modelli di una
  specifica e il ledger del progetto.
- **Controllare il piano prima che lo usino gli agenti.** `wayloop validate` controlla brief,
  specifiche e roadmap rispetto ai loro schemi versionati. Ogni errore indica il file, la riga
  e la correzione da scrivere.
- **Vedere la configurazione in vigore.** `wayloop config show` elenca ogni impostazione con
  la provenienza del suo valore.

## Come funziona

Ogni concetto qui sotto ha una pagina con i dettagli.

- **Una macchina a stati decide ogni passo.** La stessa situazione porta sempre allo stesso
  passo successivo, quindi il processo si può verificare con test e il suo risultato si può
  ripetere.
  [Il loop](https://salvo8519.github.io/wayloop/it/concepts/the-loop/)
- **Un ledger registra ogni decisione.** Puoi vedere che cosa è successo, quando e perché, e una
  registrazione modificata a posteriori viene rilevata.
  [Ledger](https://salvo8519.github.io/wayloop/it/concepts/ledger/)
- **Contratti JSON.** Agenti e strumenti leggono i risultati in un formato fisso e versionato,
  con codici di errore stabili, così nulla resta affidato all'interpretazione.
  [Architettura](https://salvo8519.github.io/wayloop/it/concepts/architecture/)
- **Gate.** I punti in cui decide una persona sono espliciti, e gli agenti fanno le loro
  domande sull'issue in un formato fisso.
  [Gate](https://salvo8519.github.io/wayloop/it/concepts/gates/)
- **Profili di autonomia.** Un'unica impostazione sceglie quali gate restano a una persona e
  quali il loop supera da solo, con ogni rinuncia registrata.
  [Gate](https://salvo8519.github.io/wayloop/it/concepts/gates/)
- **Il tracker contiene il piano.** Il piano e il suo avanzamento restano leggibili nelle tue
  issue, con o senza Wayloop.
  [Lo stato nel tracker](https://salvo8519.github.io/wayloop/it/concepts/state-in-the-tracker/)

## Installazione

Non c'è ancora una release. Si compila dai sorgenti con Rust stable:

```text
git clone https://github.com/salvo8519/wayloop.git
cd wayloop
cargo build --release -p wayloop-cli
```

Il binario è `target/release/wayloop`.

## Guida rapida

Alla radice di un repository git, da un terminale interattivo:

```text
wayloop init --run-by @your-handle
```

La prima esecuzione scrive un `wayloop.toml` guida ed elenca in `to_fill` le chiavi da
compilare: i budget di token e i controlli della verifica. Compilale ed esegui di nuovo
`wayloop init`: crea le cartelle del piano, i modelli di una specifica e il ledger. Poi
controlla il piano:

```text
wayloop validate
```

Senza percorsi legge ogni brief, specifica e voce della roadmap del progetto e stampa un solo
envelope JSON: i documenti trovati, oppure gli errori con le loro correzioni. Uno stato scritto
male in una specifica:

```text
$ wayloop validate specs/0001-demo/spec.md
```

```json
{
  "code": "artifact_schema",
  "message": "The value must be one of \"draft\", \"approved\", \"surveyed\", \"implementing\", \"done\", \"superseded\".",
  "pointer": "/status",
  "expected": ["draft", "approved", "surveyed", "implementing", "done", "superseded"],
  "fix": "draft",
  "source": { "file": "specs/0001-demo/spec.md", "line": 5 }
}
```

L'output è ridotto all'errore; l'envelope completo riporta anche il comando, la diagnostica e le
versioni. Il codice di uscita è 1.

## Usarlo da un agente AI

Un agente esegue il binario e legge il suo JSON: ogni comando risponde nello stesso envelope,
con codici di errore e codici di uscita stabili, un JSON pointer al valore errato e la
correzione da scrivere, come nell'esempio sopra. Un server MCP e skill installabili, generati
dallo stesso registro dei comandi, sono nella
[roadmap](https://salvo8519.github.io/wayloop/project/roadmap/).

## Comandi

| Comando | Cosa fa |
| --- | --- |
| `wayloop init --run-by <handle>` | Scrive un `wayloop.toml` guida, poi crea la struttura del progetto e il suo ledger; lo esegue una persona da terminale |
| `wayloop validate [<path>...]` | Controlla brief, specifiche e roadmap; riporta gli errori con le loro correzioni |
| `wayloop validate --input <file>` | Controlla un input JSON canonico, per agenti e altri canali |
| `wayloop config show` | Ogni impostazione della configurazione con la sua provenienza, e le impostazioni senza valore |
| `wayloop version`, `wayloop steps` | La versione del motore e i passi del ciclo di un'issue |

Ogni comando stampa un solo envelope JSON e accetta `--input`, `--command-version`,
`--dry-run` e `--set`. Il [riferimento](https://salvo8519.github.io/wayloop/it/reference/)
descrive ogni comando; i comandi del loop sono nella
[roadmap](https://salvo8519.github.io/wayloop/project/roadmap/).

## Architettura

Un solo motore decide; adattatori sottili traducono. Il motore non chiama mai un modello, e gli
agenti non scrivono mai lo stato a mano
([ADR 0001](https://salvo8519.github.io/wayloop/project/adr/0001-rust-engine-thin-adapters/)).

| Parte | Percorso | Cosa fa oggi |
| --- | --- | --- |
| Core | [`crates/wayloop-core`](crates/wayloop-core) | Libreria Rust senza I/O con tutta la logica di decisione: il modello degli artefatti e la sua validazione, la configurazione e i suoi controlli, la macchina a stati del ciclo di un'issue con i profili di autonomia, la codifica e la verifica del ledger, e il punto di ingresso di ogni comando. |
| Contratti | [`crates/wayloop-schemas`](crates/wayloop-schemas) | I tipi di ogni contratto JSON versionato, da cui sono generati gli schemi in [`schemas/`](schemas). |
| Runtime | [`crates/wayloop-runtime`](crates/wayloop-runtime) | Legge per il core gli artefatti salvati di un progetto e la sua configurazione (file e variabili `WAYLOOP_`), applica il piano di `wayloop init` e scrive il ledger attraverso un unico scrittore con lock. Non decide nulla. |
| Riga di comando | [`crates/wayloop-cli`](crates/wayloop-cli) | Il binario `wayloop`, solo un adattatore: legge gli argomenti, chiama il core e stampa JSON. Comandi: `init`, `validate`, `config show`, `version` e `steps`. |
| Contenuti per agenti | [`.agents/`](.agents) | Ruoli e skill nel formato aperto Agent Skills, con mirror generati per Claude Code. Servono a costruire Wayloop stesso. |
| Processo | [`roadmap/`](roadmap), [`specs/`](specs), [`sprints/`](sprints), [`scripts/`](scripts) | Il piano come codice, sincronizzato con le issue di GitHub; specifiche con requisiti numerati; corsie degli sprint con percorsi disgiunti; i controlli eseguiti dalla CI. |

Dettagli in [Architettura](https://salvo8519.github.io/wayloop/it/concepts/architecture/).

## Il contratto del loop

Queste regole valgono per ogni parte di Wayloop. Vengono dalla
[costituzione](specs/constitution.md) e dalle decisioni di architettura, e cambiarne una
richiede un nuovo ADR e l'approvazione del maintainer.

1. **Decisioni deterministiche.** Tutta la logica di decisione vive nel core. Lo stesso stato
   e lo stesso evento producono sempre lo stesso stato successivo. Un modello non dichiara mai
   finito il proprio lavoro: lo fa un controllo deterministico.
2. **Contratti JSON.** Ogni ingresso e ogni uscita che attraversano il confine del motore sono
   JSON con uno schema versionato; una modifica incompatibile è una nuova versione, mai una
   modifica della vecchia. Un unico envelope per tutti i comandi, con codici di errore e codici
   di uscita stabili, è descritto
   nell'[ADR 0009](https://salvo8519.github.io/wayloop/project/adr/0009-contract-guidelines/).
3. **Gate.** Gli stati di approvazione (il verbale del comitato, la roadmap, una specifica
   approvata, un merge) sono gate di una persona, salvo quando il profilo di autonomia del
   progetto vi rinuncia
   ([ADR 0032](https://salvo8519.github.io/wayloop/project/adr/0032-configurable-autonomy-profiles/)).
   Ogni rinuncia è registrata con la policy che la consente, mai come approvazione di una
   persona; l'ampliamento dell'autonomia e le azioni sensibili per la sicurezza passano sempre
   da una persona. Gli agenti fanno domande sull'issue, in un formato fisso.
   Nel core di oggi i profili di autonomia sono un'unica tabella, da cui il motore calcola i
   gate che restano a una persona; l'approvazione di un merge viene ritirata quando un
   controllo obbligatorio fallisce, viene caricato nuovo codice o la pull request viene chiusa.
4. **Ledger.** Il ledger è in sola aggiunta, concatenato da hash e scritto solo dal motore.
   Lo stato è una funzione del ledger e si verifica con il replay. Le uscite dei modelli entrano
   nello stato solo dopo la validazione dello schema.
5. **Il tracker è la base dati.** Il piano vive nelle issue, le specifiche nel repository. Un
   progetto resta leggibile senza Wayloop.
6. **Il costo si misura.** Ogni fase ha un budget di token. Niente embedding e niente vector
   store ([ADR 0004](https://salvo8519.github.io/wayloop/project/adr/0004-no-embeddings/)).

Lo stato di ogni decisione è
nell'[indice degli ADR](https://salvo8519.github.io/wayloop/project/adr/).

## Sviluppato in modo aperto, a partire dalle specifiche

Wayloop è costruito con il processo che descrive. Ogni modifica parte da un'issue della
[roadmap](roadmap/roadmap.yaml); il comportamento del motore parte da una specifica con
requisiti numerati ([`specs/`](specs/README.md)); le scelte strutturali partono da un ADR.
Agenti e persone seguono le stesse regole ([AGENTS.md](AGENTS.md)), e la CI controlla il piano,
le convenzioni, lo stile e la documentazione a ogni pull request.

- Comincia da [CONTRIBUTING.md](CONTRIBUTING.md).
- La documentazione è pubblicata in [inglese](https://salvo8519.github.io/wayloop/) e in
  [italiano](https://salvo8519.github.io/wayloop/it/), ricostruita a ogni modifica su `main`.
  Gli agenti possono leggere [`llms.txt`](https://salvo8519.github.io/wayloop/llms.txt).

## Licenza

[Apache License 2.0](LICENSE).
