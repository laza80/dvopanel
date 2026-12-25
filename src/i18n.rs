//! Prevod interfejsa. Srpski tekst u kodu je ključ; za engleski se uzima prevod iz tabele.
//! Tekstovi sa parametrima koriste `{}` i makro `tr!`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Lang {
    En,
    Sr,
}

static LANG: AtomicU8 = AtomicU8::new(0);

pub fn set_lang(l: Lang) {
    LANG.store(if l == Lang::Sr { 1 } else { 0 }, Ordering::Relaxed);
}

pub fn lang() -> Lang {
    if LANG.load(Ordering::Relaxed) == 1 { Lang::Sr } else { Lang::En }
}

fn table() -> &'static HashMap<&'static str, &'static str> {
    static T: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    T.get_or_init(|| EN.iter().copied().collect())
}

/// Prevod teksta bez parametara.
pub fn t(sr: &'static str) -> &'static str {
    match lang() {
        Lang::Sr => sr,
        Lang::En => table().get(sr).copied().unwrap_or(sr),
    }
}

/// Popunjava `{}` redom datim vrednostima.
pub fn fill(tmpl: &str, args: &[&dyn std::fmt::Display]) -> String {
    let mut out = String::with_capacity(tmpl.len() + 16);
    let mut it = args.iter();
    let mut rest = tmpl;
    while let Some(i) = rest.find("{}") {
        out.push_str(&rest[..i]);
        if let Some(a) = it.next() {
            out.push_str(&a.to_string());
        }
        rest = &rest[i + 2..];
    }
    out.push_str(rest);
    out
}

#[macro_export]
macro_rules! tr {
    ($s:literal) => { $crate::i18n::t($s).to_string() };
    ($s:literal, $($a:expr),+ $(,)?) => {
        $crate::i18n::fill($crate::i18n::t($s), &[$(&$a as &dyn std::fmt::Display),+])
    };
}

const EN: &[(&str, &str)] = &[
    ("   razlika: {} / {}", "   difference: {} / {}"),
    ("  … i još {}", "  … and {} more"),
    (" i još {}", " and {} more"),
    (" sa tekstom „{}”", " containing “{}”"),
    (" · {} rezultata", " · {} results"),
    ("(pakuje se u privremeni folder, pa)\n", "(packed into a temporary folder first, then)\n"),
    ("(raspakuje se u privremeni folder, pa)\n", "(extracted into a temporary folder first, then)\n"),
    ("Arhiva", "Archive"),
    ("Arhiva je otvorena samo za čitanje.", "The archive is open read-only."),
    ("Arhiva ne može da se napravi unutar foldera koji se pakuje.", "The archive cannot be created inside a folder being packed."),
    ("Autorizacija je otkazana ili nije uspela.", "Authorization was cancelled or failed."),
    ("Ažuriranje", "Update"),
    ("Binarni fajlovi se razlikuju, prva razlika na bajtu {}.\nVeličine: {} i {}.", "Binary files differ, first difference at byte {}.\nSizes: {} and {}."),
    ("Biće izvršeno:", "Will run:"),
    ("Brisanje", "Delete"),
    ("Brisanje kao administrator je trajno (bez otpada).", "Deleting as administrator is permanent (no trash)."),
    ("Dostupna je verzija {} (trenutna: {}).", "Version {} is available (current: {})."),
    ("Fajlovi se razlikuju po veličini ({} i {}).", "The files differ in size ({} and {})."),
    ("Fajlovi se razlikuju, prva razlika na bajtu {}.", "The files differ, first difference at byte {}."),
    ("Fajlovi su identični (binarno poređenje).", "The files are identical (binary comparison)."),
    ("Fajlovi su identični.", "The files are identical."),
    ("Folder ne postoji: {}", "Folder does not exist: {}"),
    ("Folder „{}” ne može da se kopira u samog sebe.", "Folder “{}” cannot be copied into itself."),
    ("Folderi su isti (po imenu, veličini i datumu).", "The folders are the same (by name, size and date)."),
    ("Format:", "Format:"),
    ("Greška", "Error"),
    ("Greška pri upisu", "Write error"),
    ("Greška pri čitanju", "Read error"),
    ("Greška pri čitanju arhive: {}", "Error reading archive: {}"),
    ("Greška: {}", "Error: {}"),
    ("Idi na fajl", "Go to file"),
    ("Ime arhive:", "Archive name:"),
    ("Ime fajla:", "File name:"),
    ("Ime{}", "Name{}"),
    ("Iseci", "Cut"),
    ("Iz arhive se može samo kopirati (raspakovati).", "Files can only be copied (extracted) out of an archive."),
    ("Izaberi jednu ili više arhiva.", "Select one or more archives."),
    ("Izmenjeno{}", "Modified{}"),
    ("Izvor i odredište su isti folder.", "Source and destination are the same folder."),
    ("Izvršava se kao administrator…", "Running as administrator…"),
    ("Još nema nijednog.", "None yet."),
    ("Komanda nije uspela (kod {}).", "The command failed (code {})."),
    ("Kopiraj", "Copy"),
    ("Kopiraj putanju", "Copy path"),
    ("Kopiraj u drugi panel", "Copy to other panel"),
    ("Kopiranje", "Copy"),
    ("Nalepi", "Paste"),
    ("Nalepiti se može samo u običan folder.", "You can only paste into a regular folder."),
    ("Napravi", "Create"),
    ("Nastavi kao administrator", "Continue as administrator"),
    ("Ne mogu da napravim", "Cannot create"),
    ("Ne mogu da napravim folder", "Cannot create folder"),
    ("Ne mogu da napravim link", "Cannot create link"),
    ("Ne mogu da obrišem", "Cannot delete"),
    ("Ne mogu da otvorim", "Cannot open"),
    ("Ne mogu da otvorim arhivu: {}", "Cannot open archive: {}"),
    ("Ne mogu da otvorim folder", "Cannot open folder"),
    ("Ne mogu da otvorim folder: {}", "Cannot open folder: {}"),
    ("Ne mogu da pokrenem xdg-open.", "Cannot start xdg-open."),
    ("Ne mogu da pokrenem {}: {}", "Cannot start {}: {}"),
    ("Ne mogu da preimenujem", "Cannot rename"),
    ("Ne mogu da premestim", "Cannot move"),
    ("Ne mogu da prepišem", "Cannot overwrite"),
    ("Ne mogu da prepišem folder „{}” fajlom.", "Cannot overwrite folder “{}” with a file."),
    ("Ne mogu da pročitam", "Cannot read"),
    ("Ne mogu da pročitam link", "Cannot read link"),
    ("Ne može", "Not possible"),
    ("Neispravna putanja: {}", "Invalid path: {}"),
    ("Nemate dozvolu da vidite sadržaj ovog foldera.", "You don't have permission to view this folder."),
    ("Nemate dozvolu za upis u „{}”.", "You don't have write permission for “{}”."),
    ("Nepoznat format arhive", "Unknown archive format"),
    ("Nije pronađen terminal (konsole).", "No terminal found (konsole)."),
    ("Nova verzija Dvopanela", "New Dvopanel version"),
    ("Nova verzija je instalirana", "The new version is installed"),
    ("Novi folder", "New folder"),
    ("Novi folder se pravi samo u običnom folderu.", "New folders can only be created in a regular folder."),
    ("Obriši", "Delete"),
    ("Obriši (u otpad)", "Delete (to trash)"),
    ("Obriši trajno", "Delete permanently"),
    ("Obriši trajno (bez otpada)", "Delete permanently (no trash)"),
    ("Odredišni folder ne postoji.", "The destination folder does not exist."),
    ("Odredišni folder ne postoji:\n{}", "The destination folder does not exist:\n{}"),
    ("Odredište mora biti običan folder.", "The destination must be a regular folder."),
    ("Omiljeni folderi", "Favorite folders"),
    ("Omiljeni folderi (Ctrl+D)", "Favorite folders (Ctrl+D)"),
    ("Operacija je otkazana.", "The operation was cancelled."),
    ("Otkaži", "Cancel"),
    ("Otvaram arhivu…", "Opening archive…"),
    ("Otvori", "Open"),
    ("Otvori spoljnim programom", "Open with default app"),
    ("Ovaj korisnik nema sudo prava.", "This user has no sudo rights."),
    ("Označeno levo: {}, desno: {}.\nOznačeni su fajlovi koji postoje samo na jednoj strani,\nili su noviji/drugačiji od para na drugoj strani.", "Selected left: {}, right: {}.\nSelected are files that exist on one side only,\nor are newer/different than their counterpart."),
    ("Pakovanje", "Pack"),
    ("Podfolderi", "Subfolders"),
    ("Pogrešna lozinka.", "Wrong password."),
    ("Poređenje foldera", "Compare folders"),
    ("Poređenje sadržaja", "Compare contents"),
    ("Postavi kursor na fajl u levom i fajl u desnom panelu,\nili označi tačno dva fajla u jednom panelu.", "Put the cursor on a file in the left and in the right panel,\nor select exactly two files in one panel."),
    ("Potvrdi", "Confirm"),
    ("Preimenovanje", "Rename"),
    ("Preimenuj", "Rename"),
    ("Premesti", "Move"),
    ("Premesti u drugi panel", "Move to other panel"),
    ("Premesti u otpad", "Move to trash"),
    ("Premeštanje", "Move"),
    ("Premeštanje u otpad…", "Moving to trash…"),
    ("Premeštanje u otpad nije uspelo: {}", "Moving to trash failed: {}"),
    ("Prepiši", "Overwrite"),
    ("Prepiši postojeće fajlove", "Overwrite existing files"),
    ("Preskoči postojeće", "Skip existing"),
    ("Pretraga", "Search"),
    ("Preuzeti fajl nije ispravan (SHA-256 se ne poklapa). Ažuriranje je otkazano.", "The downloaded file is corrupt (SHA-256 mismatch). Update cancelled."),
    ("Preuzimanje nije uspelo: {}", "Download failed: {}"),
    ("Preuzimanje prekinuto: {}", "Download interrupted: {}"),
    ("Preuzmi i instaliraj", "Download and install"),
    ("Prikaži u panelu", "Show in panel"),
    ("Privremeni folder: {}", "Temporary folder: {}"),
    ("Program je u „{}”, gde nemaš dozvolu za upis.\nAžuriraj komandom:\ncurl -fsSL https://raw.githubusercontent.com/{}/main/install.sh | sh", "The program is in “{}”, where you have no write permission.\nUpdate with:\ncurl -fsSL https://raw.githubusercontent.com/{}/main/install.sh | sh"),
    ("Radi samo za obične foldere.", "Works only for regular folders."),
    ("Raspakivanje", "Extract"),
    ("Raspakivanje iz arhive", "Extract from archive"),
    ("Raspakuj", "Extract"),
    ("Raspakuj na drugi panel", "Extract to other panel"),
    ("Raspakuj…", "Extract…"),
    ("Razlikuj velika i mala slova", "Case sensitive"),
    ("Rezultati kao lista u aktivnom panelu — mogu da se kopiraju, brišu…", "Results as a list in the active panel — copy, delete…"),
    ("Sadrži tekst:", "Containing text:"),
    ("Samo razlike", "Differences only"),
    ("Sistem će tražiti vašu lozinku (pkexec).", "The system will ask for your password (pkexec)."),
    ("Skriveni fajlovi", "Hidden files"),
    ("Spakuj", "Pack"),
    ("Spakuj…", "Pack…"),
    ("Spisak izmena: github.com/{}/releases", "Changes: github.com/{}/releases"),
    ("Svaku arhivu u poseban folder (po imenu arhive)", "Each archive into its own folder (named after it)"),
    ("Svetla / tamna tema", "Light / dark theme"),
    ("Tekst je isti, razlikuju se samo završeci redova ili kodiranje.", "The text is the same; only line endings or encoding differ."),
    ("Terminal ovde", "Terminal here"),
    ("Traži u:", "Search in:"),
    ("Tražiće se vaša sudo lozinka.", "Your sudo password will be requested."),
    ("U folder:", "To folder:"),
    ("U odredištu već postoji {} {}:", "The destination already contains {} {}:"),
    ("U otvorenu arhivu se ne može kopirati.\nZa pravljenje arhive koristi Spakuj (Alt+F5).", "You cannot copy into an open archive.\nTo create an archive use Pack (Alt+F5)."),
    ("U redu", "OK"),
    ("Spoljni terminal ovde", "External terminal here"),
    ("Ljuska je završila rad. Pritisni Enter za novu.", "The shell has exited. Press Enter for a new one."),
    ("Ne mogu da pokrenem terminal: {}", "Cannot start the terminal: {}"),
    ("Dozvola za pokretanje", "Execute permission"),
    ("Ne mogu da promenim prava", "Cannot change permissions"),
    ("Pokretanje programa", "Run program"),
    ("Označi kao izvršni i pokreni", "Make executable and run"),
    ("Fajl pripada drugom korisniku, pa će biti tražena administratorska lozinka.", "The file belongs to another user, so the administrator password will be requested."),
    ("„{}” je program, ali nema pravo izvršavanja.\nDa ga označim kao izvršni i pokrenem?", "“{}” is a program but is not executable.\nMake it executable and run it?"),
    ("Ne mogu da pokrenem „{}”.", "Cannot run “{}”."),
    ("Ukloni", "Remove"),
    ("Ukloni filter (Esc)", "Remove filter (Esc)"),
    ("Upiši putanju (Ctrl+L)", "Type a path (Ctrl+L)"),
    ("Uporedi", "Compare"),
    ("Uporedi sadržaj", "Compare contents"),
    ("Veličina{}", "Size{}"),
    ("Već postoji", "Already exists"),
    ("Zatvori", "Close"),
    ("Zatvori  (Esc)", "Close  (Esc)"),
    ("arhiva · samo za čitanje", "archive · read-only"),
    ("deo imena ili *.ext", "part of name or *.ext"),
    ("ime", "name"),
    ("iz {}", "from {}"),
    ("lozinka", "password"),
    ("nepodržan format", "unsupported format"),
    ("nepoznat folder programa", "unknown program folder"),
    ("npr. *.rs; *.toml  ili deo imena (prazno = sve)", "e.g. *.rs; *.toml  or part of a name (empty = all)"),
    ("prazno = ne traži po sadržaju", "empty = don't search contents"),
    ("preuzimam novu verziju…", "downloading new version…"),
    ("pronađeno {}, pregledano {}", "found {}, scanned {}"),
    ("pronađeno {}, pregledano {} …  {}", "found {}, scanned {} …  {}"),
    ("slobodno {} od {}", "{} free of {}"),
    ("{}   ·   označeno {} ({})", "{}   ·   {} selected ({})"),
    ("{} (filtrirano od {})", "{} (filtered from {})"),
    ("{} foldera, {} fajlova", "{} folders, {} files"),
    ("{} od {}   ·   {} / {} fajlova", "{} of {}   ·   {} / {} files"),
    ("{} stavki: {}", "{} items: {}"),
    ("{} stavki: {}{}", "{} items: {}{}"),
    ("{} „{}”: {}", "{} “{}”: {}"),
    ("{}\nSlobodno {} od {}", "{}\n{} free of {}"),
    ("Čeka se potvrda lozinke…", "Waiting for password…"),
    ("„{}”", "“{}”"),
    ("„{}” je folder", "“{}” is a folder"),
    ("„{}” već postoji.", "“{}” already exists."),
    ("↻ Restartuj za {}", "↻ Restart for {}"),
    ("⌂  Početna", "⌂  Home"),
    ("■ Zaustavi", "■ Stop"),
    ("▲ Prethodna", "▲ Previous"),
    ("▼ Sledeća", "▼ Next"),
    ("✕ zatvori rezultate", "✕ close results"),
    ("⬆ Nova verzija {}", "⬆ New version {}"),
    ("＋  Dodaj ovaj folder", "＋  Add this folder"),
    ("🔎 Traži", "🔎 Search"),
    ("🔒 Ponovi kao administrator", "🔒 Retry as administrator"),
    ("🔒 Potrebna su administratorska prava", "🔒 Administrator rights required"),
    ("🔒 administratorski režim", "🔒 administrator mode"),
    ("🔒 sudo lozinka", "🔒 sudo password"),
    // dodato ručno
    ("{} stavki", "{} items"),
    ("Font u panelima", "Font in panels"),
    ("Zamućenje", "Blur"),
    ("uključeno", "on"),
    ("jačina", "strength"),
    ("KDE podešavanje: važi za sve prozore sa zamućenjem (Podešavanja sistema → Efekti radne površine → Zamućenje).", "KDE setting: applies to all blurred windows (System Settings → Desktop Effects → Blur)."),
    ("Windows acrylic efekat (jačina je fiksna).", "Windows acrylic effect (fixed strength)."),
    ("Potreban je KDE Plasma (KWin).", "Requires KDE Plasma (KWin)."),
    ("Podrazumevani (Segoe UI)", "Default (Segoe UI)"),
    ("Providnost", "Transparency"),
    ("Uključuje se posle ponovnog pokretanja programa.", "Takes effect after restarting the program."),
    ("Zamućenje nije dostupno; pozadina je samo providna.", "Blur is not available; the background is only transparent."),
    ("Windows će zatražiti dozvolu administratora (UAC).", "Windows will ask for administrator permission (UAC)."),
    ("Neispravan opis posla.", "Invalid job description."),
    ("Otvori ovu lokaciju i u desnom panelu (Ctrl+Shift+→)", "Open this location in the right panel too (Ctrl+Shift+→)"),
    ("Otvori ovu lokaciju i u levom panelu (Ctrl+Shift+←)", "Open this location in the left panel too (Ctrl+Shift+←)"),
    ("Nazad (Alt+←)", "Back (Alt+←)"),
    ("Napred (Alt+→)", "Forward (Alt+→)"),
    ("Kopirano", "Copied"),
    ("O programu", "About"),
    ("Podešavanja i O programu", "Settings and About"),
    ("Podešavanja", "Settings"),
    ("Jezik", "Language"),
    ("Tema", "Theme"),
    ("Tamna", "Dark"),
    ("Svetla", "Light"),
    ("Božićna", "Christmas"),
    ("Font", "Font"),
    ("Podrazumevani (Noto Sans)", "Default (Noto Sans)"),
    ("Veličina liste", "List size"),
    ("Ctrl + točkić miša iznad liste, ili Ctrl + / Ctrl − / Ctrl 0", "Ctrl + mouse wheel over the list, or Ctrl + / Ctrl − / Ctrl 0"),
    ("Verzija {}", "Version {}"),
    ("Build: {}", "Build: {}"),
    ("Build: {}  ·  commit {}", "Build: {}  ·  commit {}"),
    ("Licenca: Unlicense (javno vlasništvo)", "License: Unlicense (public domain)"),
    ("Proveravam…", "Checking…"),
    ("Imaš najnoviju verziju.", "You have the latest version."),
    ("Verzija {} je instalirana — restartuj program.", "Version {} is installed — restart the program."),
    ("Razvojna verzija — automatsko ažuriranje je isključeno.", "Development build — automatic updates are off."),
    ("Proveri ažuriranja", "Check for updates"),
    ("Ekst{}", "Ext{}"),
    ("Filter prikazuje samo stavke čije ime odgovara:\n• bez * i ? — ime sadrži taj tekst (npr. 'foto')\n• * = bilo šta, ? = jedan znak (npr. '*.jpg', 'izv??.pdf')\n• više šablona odvojenih sa ; (npr. '*.jpg; *.png')\nVelika i mala slova se ne razlikuju. Folderi se takođe filtriraju.\nPokreće se kucanjem slova u panelu ili Ctrl+F; Esc ga uklanja.",
     "The filter shows only items whose name matches:\n• without * and ? — the name contains that text (e.g. 'photo')\n• * = anything, ? = one character (e.g. '*.jpg', 'rep??.pdf')\n• several patterns separated by ; (e.g. '*.jpg; *.png')\nCase does not matter. Folders are filtered too.\nStart it by typing letters in a panel or Ctrl+F; Esc removes it."),
    ("deo imena, *.jpg ili *.jpg; *.png", "part of name, *.jpg or *.jpg; *.png"),
    ("stavka", "item"),
    ("stavki", "items"),
    ("Jezik: srpski / engleski", "Language: English / Serbian"),
    ("Božićna tema", "Christmas theme"),
];

#[cfg(test)]
mod tests {
    #[test]
    fn fill_works() {
        assert_eq!(super::fill("{} od {}", &[&1, &"x"]), "1 od x");
    }
}
