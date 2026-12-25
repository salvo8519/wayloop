---
source: getting-started/index.md
source_hash: 9a2e3d41567c
---
# Per iniziare

Questa sezione serve a installare Wayloop e a usarlo su un primo progetto. Wayloop non ha
ancora una release: si compila dai sorgenti con Rust stable.

```console
$ git clone https://github.com/salvo8519/wayloop.git
$ cd wayloop
$ cargo build --release -p wayloop-cli
```

Il binario è `target/release/wayloop`. Alla radice di un repository git, da un terminale
interattivo, `wayloop init --run-by @your-handle` scrive un `wayloop.toml` guida; compila le
chiavi che elenca in `to_fill` ed eseguilo di nuovo per creare la struttura del progetto e il
suo ledger ([wayloop init](../reference/init.md)). Poi `wayloop validate` controlla brief,
specifiche e roadmap del progetto ([wayloop validate](../reference/validate.md)).

Il lavoro verso la prima release è nella
[roadmap](https://salvo8519.github.io/wayloop/project/roadmap/).
