<!-- i18n source: README.md source_hash: af043894d167 -->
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

> Stato: pre-alpha, nessuna release ancora. Il motore si costruisce in pubblico: ciò che
> funziona già è in [Cosa funziona oggi](#cosa-funziona-oggi), ciò che viene dopo nella
> [roadmap](https://salvo8519.github.io/wayloop/project/roadmap/).

## Cosa funziona oggi

Il motore deterministico conta circa 50.000 righe di Rust e oltre 800 test, costruiti a
partire da quattro specifiche approvate.

- **`wayloop validate`** legge brief, specifiche e roadmap di un progetto e li controlla
  contro i loro schemi versionati. Ogni errore indica il file, la riga, i valori ammessi e la
  correzione da scrivere, in JSON che un agente può applicare senza indovinare.
- **La macchina a stati del ciclo di un'issue**: la tabella completa di circa 60 transizioni,
  con guardie, condizioni nominate e profili di autonomia, verificata riga per riga contro la
  specifica.
- **Il ledger**: righe solo in aggiunta, concatenate con hash, con un verificatore che
  riconosce una catena rotta o di formato estraneo.
- **Contratti JSON**: `validate` risponde in un envelope versionato con codici di errore e
  codici di uscita stabili; gli altri comandi passano allo stesso envelope a seguire.

Uno stato scritto male in una specifica:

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

**In corso**, verso una dimostrazione completa: `wayloop init` crea un progetto, un'issue
percorre tutto il suo ciclo su fixture locali con ogni decisione registrata nel ledger, e
`wayloop next` e `wayloop status` mostrano il lavoro pronto e lo stato.

## Perché Wayloop

Gli agenti di programmazione scrivono codice in fretta. I progetti però falliscono ancora nel
lavoro intorno al codice: intenti mai scritti, piani che si allontanano da ciò che viene
davvero costruito, sessioni che il prossimo agente non riesce a riprendere, costi che nessuno
misura.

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

## Installazione

Non c'è ancora una release. Si compila dai sorgenti con Rust stable:

```text
git clone https://github.com/salvo8519/wayloop.git
cd wayloop
cargo build --release -p wayloop-cli
```

Il binario è `target/release/wayloop`.

## Guida rapida

Dalla radice di un progetto che tiene il piano nella struttura di Wayloop (questo repository
lo fa):

```text
wayloop validate
```

Senza percorsi legge ogni brief, specifica e roadmap del progetto e stampa un solo envelope
JSON: i documenti trovati, oppure gli errori con le loro correzioni.

## Usarlo da un agente AI

Un agente esegue il binario e legge il suo JSON: ogni output ha lo stesso envelope, con codici
di errore stabili, un JSON pointer e la correzione da scrivere. Un server MCP e skill
installabili, generati dallo stesso registro dei comandi, sono nella
[roadmap](https://salvo8519.github.io/wayloop/project/roadmap/).

## Comandi

| Comando | Cosa fa |
| --- | --- |
| `wayloop validate [<path>...]` | Controlla brief, specifiche e roadmap; riporta gli errori con le loro correzioni |
| `wayloop validate --input <file>` | Controlla un input JSON canonico, per agenti e altri canali |
| `wayloop version`, `wayloop steps` | La versione del motore e i passi del ciclo di un'issue |

Il [riferimento](https://salvo8519.github.io/wayloop/it/reference/) descrive ogni comando; i
comandi del loop sono nella [roadmap](https://salvo8519.github.io/wayloop/project/roadmap/).

## Architettura

Un solo motore decide; adattatori sottili traducono. Il motore non chiama mai un modello, e gli
agenti non scrivono mai lo stato a mano
([ADR 0001](https://salvo8519.github.io/wayloop/project/adr/0001-rust-engine-thin-adapters/)).

| Parte | Percorso | Cosa fa oggi |
| --- | --- | --- |
| Core | [`crates/wayloop-core`](crates/wayloop-core) | Libreria Rust senza I/O con tutta la logica di decisione: il modello degli artefatti e la sua validazione, la macchina a stati del ciclo di un'issue, la codifica e la verifica del ledger. |
| Contratti | [`crates/wayloop-schemas`](crates/wayloop-schemas) | I tipi di ogni contratto JSON versionato, da cui sono generati gli schemi in [`schemas/`](schemas). |
| Runtime | [`crates/wayloop-runtime`](crates/wayloop-runtime) | Legge i file di un progetto e il ledger per il core. Non decide nulla. |
| Riga di comando | [`crates/wayloop-cli`](crates/wayloop-cli) | Il binario `wayloop`, solo un adattatore: legge gli argomenti, chiama il core e stampa JSON. |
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
   da una persona. Gli agenti fanno domande sull'issue, in un formato fisso. Nel core di oggi, `merge` è il passo di approvazione del ciclo di un'issue.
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
