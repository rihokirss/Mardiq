# Mardiqi proovileht

Klõpsa sisukorras peatükil, et seda avada. Sisukorra kõrval olev nool peidab loendi.

<!-- toc -->

## Materjalide nimekiri

Lohista esimesest lahtrist üle kahe rea ja kahe veeru. Kopeeri valik klahvidega **Ctrl+C** ja kleebi see teise tabeli viimasesse lahtrisse. **Ctrl+Z** võtab kleepimise tagasi.

| Materjal | Ühik | Kogus |
| :--- | :---: | ---: |
| Kaabel | m | 120 |
| Kaabliredel | m | 24 |
| Harukarp | tk | 8 |

<!-- table-no-header -->
| Varu | 10% |
| :--- | ---: |
| Tarneaeg | 7 päeva |

Klõpsa tabelite vahel ilmuval joonel ja kirjuta sinna uus lõik. Vasakult **+** menüüst saad valida ka pealkirja, pildi või muu ploki.

> [!TIP]
> Vali selle märkuse tööriistaribalt tsitaat või muuda märkus tavatekstiks.

## Kontroll enne väljastamist

- [ ] Kogused on üle kontrollitud.
- [ ] Skeem vastab muudatustele.
- [ ] PDF-i sisukord ja leheküljenumbrid on kontrollitud.

<!-- pagebreak -->

## Kooskõlastuse vooskeem

Tee skeemil topeltklõps. Klõpsa kujundil või joonel ja proovi hõljuvas menüüs muuta kujundi kuju või joone stiili. Uue ühenduse loomiseks lohista sinisest punktist teise kujundini.

~~~mermaid
flowchart LR
  A["Koosta projekt"]
  B{"Sobib?"}
  C("Väljasta PDF")
  D["Täienda projekti"]
  A --> B
  B -->|"Jah"| C
  B -->|"Ei"| D
  D -.-> A
  linkStyle 3 stroke:#527d54,stroke-width:2.5px
  %% mardiq-route 1 elbow
  %% mardiq-pos A 0 0
  %% mardiq-pos B 245 0
  %% mardiq-pos C 490 0
  %% mardiq-pos D 122 165
~~~

### Leheküljepiir

Vajuta selle lõigu keskel **Ctrl+Enter**. Vaata tulemust PDF-is, mille saad eksportida klahvidega **Ctrl+P**.
