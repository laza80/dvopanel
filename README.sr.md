# Dvopanel

[English](README.md) · **Srpski**

Dvopanelni fajl menadžer za Linux (Kubuntu) i Windows, napisan u Rustu (egui).

## Jezik i izgled

U naslovnoj traci: **EN/SR** menja jezik (podrazumevano engleski), **☀/🌙** svetlu i tamnu temu,
a **❄** uključuje diskretnu božićnu varijantu obe teme. Izbor se pamti.

## Podešavanja i O programu

**⚙** u naslovnoj traci (ili klik na logo) otvara Podešavanja: jezik, tema, **font u panelima** (bilo koji font
instaliran na sistemu; natpisi i dugmad ostaju u sistemskom fontu) i **veličina liste**. Isti prozor prikazuje verziju, datum builda i proveru ažuriranja.

- **Ctrl + točkić miša** iznad liste (ili Ctrl + / Ctrl − / Ctrl 0) menja veličinu redova, teksta i ikonica u panelima.
- **Putanja:** klik na ime trenutnog foldera ili na prazan prostor pored putanje izabere celu putanju,
  spremnu za Ctrl+C (ili upiši novu putanju i Enter). **⧉** kopira putanju jednim klikom.
- **⮞ / ⮜** (ili **Ctrl+Shift+→ / Ctrl+Shift+←**) otvara lokaciju aktivnog panela i u drugom panelu.
- **← / →** pored putanje (ili **Alt+← / Alt+→**, ili bočni tasteri miša) vraćaju nazad i napred kroz foldere,
  arhive i rezultate pretrage koje je panel posetio.
- **Providnost** (Podešavanja, 0–20 % u koracima od 1 %, podrazumevano 3 % na Linux-u): pozadina prozora postaje providna.
- **Zamućenje**: radnu površinu iza prozora zamućuje KDE-ov kompozitor (Wayland i X11). U Podešavanjima se KDE efekat
  zamućenja uključuje i podešava mu se **jačina (1–15)** — to je sistemsko KDE podešavanje i važi za sve prozore sa
  zamućenjem. Na Windows-u se koristi acrylic efekat (fiksna jačina), a providnost je podrazumevano isključena.

## Instalacija

### Windows 10/11 (x64)

U PowerShell-u, jednom komandom, bez administratorskih prava:

```powershell
irm https://raw.githubusercontent.com/laza80/dvopanel/main/install.ps1 | iex
```

Program ide u `%LOCALAPPDATA%\Programs\Dvopanel`, sa prečicom u Start meniju, i sam se ažurira kao na Linux-u.
Ovako instaliran ne izaziva SmartScreen upozorenje. Ako umesto toga skineš `dvopanel-x86_64-windows.exe` iz Releases
preko browsera, Windows upozorava da program nije potpisan: *Više informacija → Ipak pokreni*.
Operacije koje traže administratora (npr. kopiranje u `C:\Program Files`) traže dozvolu kroz standardni UAC prozor.

### Linux

Na Kubuntu 24.04 ili novijem (x86_64), jednom komandom, bez sudo:

```sh
curl -fsSL https://raw.githubusercontent.com/laza80/dvopanel/main/install.sh | sh
```

Program ide u `~/.local/bin/dvopanel`, a ikonica i prečica u meni aplikacija.
Ista komanda služi i za ručno ažuriranje.

## Ažuriranje

Dvopanel jednom dnevno proveri da li na GitHub-u postoji nova verzija. Ako postoji, u naslovnoj traci se
pojavi dugme **„⬆ Nova verzija …“**. Posle potvrde program preuzme novu verziju, proveri je (SHA-256),
zameni staru i ponudi **„↻ Restartuj“**. Bez sudo; bez interneta se provera tiho preskače.
Isključivanje: promenljiva okruženja `DVOPANEL_NO_UPDATE=1`.

## Objavljivanje nove verzije (za razvoj)

1. Promeni `version` u `Cargo.toml` (npr. `0.3.0`), commit-uj i pošalji na `main`.
2. GitHub Actions vidi novu verziju, sam kompajlira program, napravi tag `v0.3.0` i objavi Release (oko 5–10 minuta).
3. Svi instalirani Dvopaneli će ponuditi ažuriranje.

Commit-ovi bez promene verzije ne objavljuju ništa.

Kompajliranje ručno: `cargo build --release` (Rust: https://rustup.rs), pa `sh install.sh --build`.

## Miš (kao u Total Commanderu)

| Radnja | Šta radi |
|---|---|
| Levi klik | kursor na stavku |
| Levi klik na stavku koja je već pod kursorom | preimenovanje (izabrano je ime bez ekstenzije) |
| Dvoklik | otvori folder, fajl ili arhivu |
| Desni klik (kratak) | označi / odznači stavku |
| Desni klik + prevlačenje | označi više stavki odjednom |
| Desni klik (zadržan ~½ s) | meni sa opcijama |
| Ctrl+klik / Shift+klik | označavanje kao u drugim programima |

## Prevlačenje (drag & drop)

- **Levim tasterom** prevuci fajlove iz jednog panela u drugi (ili na folder u bilo kojoj listi): pusti = **kopiraj**,
  drži **Shift** = **premesti**. Pojavi se ista potvrda kao kod F5/F6. Prevlačenje iz arhive raspakuje. Esc otkazuje.
- Fajlovi spušteni **iz Dolphin-a / Explorer-a** u panel kopiraju se tamo (Windows i KDE X11 sesija;
  na Plasma Wayland-u grafička biblioteka još ne prima spuštene fajlove).
- Prevlačenje iz Dvopanela **u druge programe** nije podržano — koristi F5/F6.

## Tastatura

Dugme svakog diska prikazuje slobodan prostor i trakicu popunjenosti (crveno ispod 10 % slobodnog).

| Taster | Radnja |
|---|---|
| Tab | prebaci na drugi panel |
| ↑ ↓ PgUp PgDn Home End | kretanje |
| Enter | otvori folder / fajl / uđi u arhivu; program (ELF ili skripta sa `#!`) se pokreće direktno, a ako nema pravo izvršavanja, Dvopanel ponudi da ga označi kao izvršni (uz lozinku ako fajl nije tvoj) |
| Shift+Enter | otvori spoljnim programom (npr. arhivu u Ark-u) |
| Backspace | folder iznad (i izlaz iz arhive) |
| Insert / Space, Shift+↑↓ | označavanje |
| Ctrl+A | označi sve / ništa |
| **Ctrl+C / Ctrl+X / Ctrl+V** | kopiraj / iseci / nalepi |
| F2 | preimenuj na licu mesta (ponovni F2: celo ime → ekstenzija → osnova) |
| F5 / F6 | kopiraj / premesti u drugi panel (iz arhive: raspakuj) |
| F7 | novi folder |
| F8 ili Del / Shift+Del | u otpad / trajno |
| F3 / F4 | pregled / izmena fajla kao teksta (Ctrl+F traži, F3 sledeće, Ctrl+S čuva; za sistemske fajlove traži lozinku) |
| F9 | ugrađeni terminal (prikaži / sakrij); prati folder aktivnog panela |
| Ctrl+Tab | fokus: terminal ⇄ paneli (ili klik mišem) |
| Shift+F9 | spoljni terminal (Konsole / Windows Terminal) u trenutnom folderu |
| **kucanje slova, Ctrl+F** | filter po imenu (`*.jpg` ili deo imena), Esc ga uklanja |
| **Alt+F7 / Ctrl+Shift+F** | pretraga po imenu i sadržaju |
| **Ctrl+K** | poređenje sadržaja dva fajla |
| **Shift+F2** | poređenje foldera (označi razlike) |
| **Alt+F5 / Alt+F9** | spakuj / raspakuj |
| **Ctrl+D** | omiljeni folderi; Ctrl+1…9 skok na n-ti |
| Ctrl+L | upiši putanju |
| Ctrl+H | skriveni fajlovi |
| Ctrl+R / Ctrl+U | osveži / zameni panele |

Ako ti KDE zauzima Alt+F7 (pomeranje prozora), koristi Ctrl+Shift+F ili dugme „Pretraga“.

## Filter

Počni da kucaš slova u panelu (ili Ctrl+F) i iznad liste se pojavi polje za filter.
Ostaju vidljive samo stavke čije ime odgovara:

- bez `*` i `?` — ime sadrži taj tekst (`foto` nalazi `leto-foto-1.jpg`)
- `*` = bilo šta, `?` = jedan znak (`*.jpg`, `izv??.pdf`)
- više šablona odvojenih sa `;` (`*.jpg; *.png`)

Velika i mala slova se ne razlikuju. Strelice vraćaju na listu, a filter ostaje; **Esc** ga uklanja.
Znak **?** pored polja prikazuje ovu pomoć.

## Kolone

Ime, **Ekst** (ekstenzija), Veličina, Izmenjeno — klik na zaglavlje sortira, ponovni klik obrće redosled.

## Arhive

- **Ulazak u arhivu** (Enter): zip, tar, tar.gz, tar.bz2, tar.xz, tar.zst, 7z, rar, i pojedinačni .gz/.xz/.bz2/.zst.
  Kroz arhivu se kreće kao kroz folder. Označene stavke se F5 ili Ctrl+C/Ctrl+V raspakuju u drugi panel.
  Enter na fajlu u arhivi raspakuje ga privremeno i otvara.
- **Spakuj** (Alt+F5): zip, tar.gz, tar.xz ili tar.zst. Arhiva se pravi u folderu drugog panela.
- **Raspakuj** (Alt+F9): označene arhive u drugi panel, po želji svaka u svoj folder.
- Arhive su samo za čitanje, pa se u otvorenu arhivu ne može direktno dodavati.
- Šifrovane arhive (sa lozinkom) za sada nisu podržane.

## Pretraga

Ime fajla prima šablone odvojene sa `;` (npr. `*.rs; *.toml`). Ako upišeš tekst, traži se i po sadržaju
(fajlovi do 256 MB). „Prikaži u panelu“ stavlja rezultate u panel kao listu, pa ih možeš kopirati, brisati i porediti.

## Poređenje

- **Ctrl+K**: kursor na fajl u levom i u desnom panelu (ili tačno dva označena fajla u jednom panelu).
  Tekst se prikazuje red po red jedan pored drugog, sa obeleženim izmenama. F8 / Shift+F8 skaču između razlika.
  Za binarne fajlove dobijaš poruku da li su isti i gde je prva razlika. Radi i sa fajlovima iz arhive.
- **Shift+F2**: označava fajlove koji postoje samo na jednoj strani, ili su noviji/drugačiji.

## Administratorska prava

Kad nemaš dozvolu za upis (npr. u `/usr/local/bin`), program pita i pokaže tačnu komandu.
Lozinku traži KDE prozor (pkexec), a ako pkexec ne postoji, sudo prozor u samom programu. Lozinka se ne čuva.
Radi i za raspakivanje i pakovanje: prvo se radi u privremenom folderu, pa se kopira kao root.

## Clipboard i drugi programi

Ctrl+C stavlja putanje fajlova u sistemski clipboard kao tekst. Ctrl+V u Dvopanelu prima i putanje
i `file://` adrese iz drugih programa. Lepljenje u Dolphin direktno (kao fajlove) nije podržano.

Podešavanja (putanje, tema, omiljeni folderi) se čuvaju u `~/.config/dvopanel/state`.
