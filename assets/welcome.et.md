# Mardiqi käsiraamat

Hea dokument on mugav nii lugeda kui ka parandada. See käsiraamat on päris Markdown-fail. Klõpsa mõnel lausel ja proovi järele.

> [!TIP]
> Ava enda dokument klahvidega **Ctrl+O** või lohista fail aknasse. Lugemisstiilidest saad muuta kogu lehekülje ilmet.

## Lugemine ja liikumine

Vasakul olev sisukord viib otse peatükini. Lülita sisse *fookusrežiim*, kui soovid jätta ekraanile ainult teksti.

Olekuribal suumi kõrval on kaks vaateikooni. Vasak näitab pidevat teksti, parem A4-lehti koos PDF-i päiste, jaluste ja leheküljenumbritega. Vajuta **F4**, klõpsa lehel lõigul, pealkirjal või tabelilahtril ja kirjuta. Lehed küljendatakse muudatuse järel uuesti. **Ctrl+Enter** lisab leheküljepiiri.

Lehevaade kasutab dokumenti salvestatud PDF-i sätteid. Piltide ja diagrammide muutmiseks kasuta pidevat vaadet.

Vali **Lugemisstiilid → ITK · Seletuskiri** või vali sama stiil PDF-i ekspordil (**Ctrl+P**). Seletuskirja kujundus kasutab suurtähtedega pealkirju ja rööpjoondatud teksti. Logo saad lisada ekspordiaknas.

## Kiirklahvid

### Failid ja vaated

| Kiirklahv | Toiming |
| --- | --- |
| Ctrl+N · Ctrl+O | Loo dokument · ava fail |
| Ctrl+S või F2 | Salvesta |
| Ctrl+Shift+S | Salvesta koopia |
| Ctrl+P | Ekspordi PDF-iks |
| F4 või Ctrl+E | Vaheta lugemis- ja muutmisvaadet |
| Ctrl+Shift+M | Vaheta dokumendi- ja lähtekoodivaadet |
| F11 · F10 | Lülita fookusrežiim sisse või välja · sulge aken |
| Ctrl++ · Ctrl+− · Ctrl+0 | Suurenda · vähenda · taasta 100% |
| Ctrl+F | Otsi dokumendist |
| F3 · Shift+F3 | Järgmine · eelmine vaste |
| Enter · Shift+Enter | Otsinguväljal järgmine · eelmine vaste |
| Esc | Sulge avatud menüü või dialoog, tühista valik või välju fookusrežiimist |

### Tekst ja objektid

Lohista hiirega ühest lõigust teise ka üle pealkirjade, loendite ja tabelite. **Ctrl+C** kopeerib valiku ühe tekstina. Tabeli sees lohistades valid lahtrid, tabelist välja lohistades kaasad terve tabeli. **Ctrl+A** valib kogu sisu, jättes välja peidetud PDF-i sätted. **Ctrl+Shift+C** säilitab plokkide Markdowni vorminduse, sealhulgas piltide viited ja diagrammide lähtekoodi.

| Kiirklahv | Toiming |
| --- | --- |
| Ctrl+Z · Ctrl+Y või Ctrl+Shift+Z | Võta tagasi · tee uuesti |
| Ctrl+B · Ctrl+I · Ctrl+K | Paks kiri · kaldkiri · link |
| Ctrl+Alt+1 kuni Ctrl+Alt+6 | Vali pealkirja tase |
| Ctrl+Alt+0 | Muuda lõik tavatekstiks |
| Enter | Alusta lõiku, jätka loendit või sama taseme pealkirja |
| Ctrl+Enter | Lisa leheküljepiir |
| Backspace lõigu alguses | Ühenda lõik eelmisega |
| Tab · Shift+Tab | Suurenda · vähenda loendipunkti taanet |
| Ctrl+A | Vali kogu dokumendi sisu |
| Ctrl+Shift+C | Kopeeri mitut plokki hõlmav valik Markdownina |
| Ctrl+C · Ctrl+X · Ctrl+V | Kopeeri · lõika · kleebi tekst, lahtrid või pilt |
| Shift+nooleklahv tabelis | Laienda või vähenda lahtrivalikut |
| Delete | Tühjenda valitud lahtrid või kustuta valitud objekt |
| Enter valitud pildil või diagrammil | Ava pildi sätted või diagrammiredaktor |

## Tabelid ja objektid

Klõpsa objektil, et avada selle tööriistariba. **…** või paremklõps avab lisatoimingud. Kahe tabeli vahele kirjutamiseks klõpsa nende vahel ilmuval joonel. Vasakul olev **+** pakub ka muid plokke.

Proovi valida ülaltoodud tabelis neli lahtrit. Lohista esimesest lahtrist diagonaalis teise ritta või hoia **Shift** all ja klõpsa valiku viimast lahtrit. **Ctrl+C** kopeerib andmed tabelarvutusse sobival kujul ka lugemisvaates. Vorminduse säilitamiseks vali **… → Kopeeri Markdownina**.

**Ctrl+V** alustab kleepimist valiku vasakust ülanurgast ja laiendab vajadusel tabelit. **Ctrl+Z** võtab kogu kleepimise korraga tagasi. Rea lõpus olev **+** lisab rea ja **−** eemaldab selle.

## Sisukord ja leheküljed

Vali **Lisa → Sisukord**. Plokis kuvatakse sellele järgnevad 1.–3. taseme pealkirjad. Klõpsa pealkirjal, et sinna liikuda. Parempoolne nool voldib sisukorra kokku. Leheküljenumbrid lisanduvad PDF-is.

Vali **Lisa → Leheküljepiir** või vajuta **Ctrl+Enter**. Lõigu keskel jätkub järgnev tekst uuel lehel. Tabelis lisatakse piir terve tabeli järele. Lähtekoodis on sisukorra märgend `<!-- toc -->` ja leheküljepiiri märgend `<!-- pagebreak -->`. Kirjuta kumbki eraldi reale.

## Teksti parandamine

Vali sõna, et lisada **rõhutus** või link. Muudatusi saad tagasi võtta mõlemas vaates. Märgi tehtuks üks ülesanne.

- [ ] Ava lugemisstiilide galerii
- [ ] Proovi tumedat stiili
- [x] Ava käsiraamat

## Kood ja joonised

Juhendid võivad sisaldada koodinäiteid, valemeid ja Mermaid-jooniseid.

~~~rust
fn main() {
    println!("Tere, Mardiq!");
}
~~~

Vali **Lisa → Diagramm** või tee alloleval vooskeemil topeltklõps. Lisa tööriistaribalt kujund ja lohista see paika. Ühenduse loomiseks lohista valitud kujundi sinisest punktist teise kujundini.

Klõpsa kujundil või ühendusel, et avada selle kõrval hõljuv menüü. Seal saad muuta silti, valida kujundi kuju või kustutada valitud objekti. Ühendusele saad valida pideva või katkendliku joone ja lisada nooleotsa ühte või mõlemasse otsa. Saad ka suunda pöörata, muuta värvi ja paksust ning valida sirge, kõvera või täisnurkse ühenduse. **Rakenda** kannab muudatused dokumenti.

Hiirega saab muuta lihtsaid Mermaid-vooskeeme. Keerukamate skeemide jaoks kasuta lähtekoodi ja eelvaadet. Mardiq säilitab kujundite asukohad ja ühenduste kuju Mermaid-kommentaarides. Teised vaaturid võivad kasutada automaatset paigutust.

~~~mermaid
flowchart LR
  A[Loe] --> B[Muuda] --> C[Salvesta]
~~~

$$E = mc^2$$
