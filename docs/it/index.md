---
hide:
- navigation
- toc
source: index.md
source_hash: 5048a985a6bd
---
<div class="wl-hero" markdown>

![Wayloop](assets/brand/mark.svg){ width="96" }

# Wayloop

<p class="wl-tagline">Spec-driven agentic loop.</p>

<p class="wl-promise">Dall'idea al codice unito, dentro le tue issue, con l'autonomia che scegli tu.</p>

Wayloop porta avanti un progetto software con gli agenti di programmazione, dalla prima idea
fino alla pull request unita. Le specifiche fissano l'intento, un loop deterministico fa
avanzare il lavoro, il piano vive nel tuo issue tracker e le persone decidono ai gate che il progetto mantiene.

I tuoi agenti scrivono il codice. Wayloop rende il lavoro intorno al codice un processo
affidabile: un motore decide se il lavoro di un agente è accettato, quale passo viene dopo e
quando deve decidere una persona, e registra ogni decisione.

[Come funziona il loop](concepts/the-loop.md){ .md-button .md-button--primary }
[Architettura](concepts/architecture.md){ .md-button }

</div>

!!! note "Stato"
    Pre-alpha, nessuna release ancora. Oggi puoi compilare Wayloop dai sorgenti, preparare un
    progetto con `wayloop init`, controllare brief, specifiche e roadmap con
    `wayloop validate`, e vedere la configurazione in vigore con `wayloop config show`
    ([riferimento](reference/index.md)). Le pagine dei concetti descrivono il progetto e
    dicono, ciascuna, che cosa ne esiste oggi. L'ordine dei lavori è nella
    [roadmap](https://salvo8519.github.io/wayloop/project/roadmap/).

## Un'issue, dall'inizio al merge

1. Il motore assegna l'issue a un solo agente, in una copia isolata del codice.
2. Quando l'agente dice che il lavoro è finito, decidono i controlli e la checklist
   dell'issue.
3. Un fallimento torna all'agente con una nota precisa; se lo stesso fallimento si ripete, si
   chiede a una persona se riprovare o fermarsi.
4. Un agente diverso rivede il lavoro; un punto contestato si rifà da solo.
5. Il codice caricato fuori dal loop rimanda il lavoro alla verifica.
6. Le modifiche sensibili attendono l'approvazione di una persona, che decade se il codice
   cambia.
7. Ogni decisione è registrata in un ledger (registro degli eventi) a cui si può solo
   aggiungere.

Questo ciclo è il progetto in costruzione. Il motore applica già circa la metà delle sue regole
nel codice, coperte da test; nessun agente lo percorre ancora. La prima esecuzione completa di
un'issue è la milestone a cui punta il lavoro adesso.

## Perché non bastano agenti con skill o un loop agentico

Fanno lavorare bene un singolo agente, ma è l'agente stesso a decidere se ha seguito il metodo,
e le regole scritte come istruzioni possono essere saltate o dimenticate. Wayloop sposta le
regole in un motore e usa gli agenti e le skill che scegli tu: dentro un task l'agente decide
come fare il lavoro; tra un task e l'altro decide il motore. Coordinare molti agenti attraverso
il motore (un agente per issue, corsie, ruoli separati, passaggi di mano, budget) è la
direzione del progetto, non una funzione già disponibile.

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
[Come funziona il loop](concepts/the-loop.md).

<div class="grid cards wl-features" markdown>

-   __Il lavoro si accetta sulle prove__

    ---

    Il "finito" di un agente è verificato da controlli deterministici, mai accettato sulla
    parola. Una macchina a stati scritta in Rust sceglie ogni passo, così la stessa situazione
    porta sempre allo stesso passo successivo.

    [Architettura](concepts/architecture.md)

-   __Il piano resta nel tuo tracker__

    ---

    Piano, avanzamento, decisioni e domande vivono nelle tue issue; le specifiche vivono nel
    repository. Togli Wayloop e il progetto resta leggibile.

    [Lo stato nel tracker](concepts/state-in-the-tracker.md)

-   __Scegli tu dove decidono le persone__

    ---

    Un profilo di autonomia stabilisce quali gate restano a una persona e quali il loop supera
    da solo, con ogni rinuncia registrata. Le domande arrivano sull'issue in un formato fisso.

    [Gate](concepts/gates.md)

-   __Ogni decisione si può verificare__

    ---

    Gli eventi si aggiungono a un ledger concatenato da hash, così una registrazione modificata a
    posteriori viene rilevata, e lo stato si può ricostruire a partire dal ledger.

    [Ledger](concepts/ledger.md)

-   __Il codice esistente si capisce prima__

    ---

    Su un codice esistente, un rilievo mappa il codice e scrive una documentazione che cita
    file e riga per ogni affermazione. Senza embedding.

    [Rilievo dei progetti esistenti](concepts/brownfield-survey.md)

-   __Il costo è un budget, non una sorpresa__

    ---

    Ogni fase ha un budget di token, e il ledger misura il costo di ogni issue, così il costo del
    loop è noto, non stimato.

    [Il loop](concepts/the-loop.md)

</div>

## Per gli agenti

Questa documentazione è pubblicata anche in testo semplice per gli agenti, in inglese:
[`llms.txt`](https://salvo8519.github.io/wayloop/llms.txt) e
[`llms-full.txt`](https://salvo8519.github.io/wayloop/llms-full.txt).
