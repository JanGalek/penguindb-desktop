# PenguinDB Desktop ve Fedora COPR

Tento postup vytváří **zdrojový RPM (SRPM)** z konkrétního Git tagu a posílá jej do COPR. COPR jej sestaví pro každou zvolenou verzi Fedory a zveřejní RPM repozitáře. Pulp je úložiště na straně COPR; vlastní server Pulp nepotřebuješ.

> **Důležité: COPR je veřejný.** SRPM včetně zdrojového kódu aplikace a přibalených závislostí si může kdokoliv stáhnout, i když je GitHub repozitář soukromý. I testovací projekt je veřejný. Před prvním uploadem si proto ověř, že chceš zveřejnit přesný obsah tagu a máš právo zveřejnit všechny jeho součásti. Automatické odesílání je ve výchozím stavu vypnuté; po jeho zapnutí push každého release tagu může zdroje zveřejnit. Neodesílej do COPR tokeny, soukromé klíče, osobní data ani jiné neveřejné soubory.

## 1. Co budeš potřebovat

- Fedora Account a přístup do [Fedora COPR](https://copr.fedorainfracloud.org/).
- Lokální klon tohoto repozitáře, Git, Rust/Cargo, Node.js, npm, `tar`, `gzip` a `rpmbuild`. Pro lokální kontrolu v čistém prostředí také `mock`.
- Dostatek volného místa: vendoring Rust závislostí, npm cache a sestavení Rustu mohou zabrat několik GB. Příprava SRPM stahuje závislosti z registrů, samotné sestavení z SRPM je používá offline.
- Počítač s Linuxem x86_64; připravený balíček nyní cílí pouze na x86_64. Nepoužívej přípravu npm cache na jiné architektuře a nepředpokládej podporu ARM.
- Oprávnění uvolnit aplikaci a všechny její závislosti podle [pravidel COPR](https://docs.copr.fedorainfracloud.org/user_documentation.html#what-i-can-build-in-copr). Projekt aplikace uvádí MIT; souhrnná hodnota `License` ve specu zahrnuje i další deklarované licence závislostí a fontů, ale není automatickým právním auditem. Před publikací a při změnách závislostí ověř všechny licence včetně přibalených zdrojů a jejich podmínky, a případně hodnotu ve specu uprav.

Na Fedoře například:

```bash
sudo dnf install git rust cargo nodejs npm rpm-build tar gzip cpio mock
```

Zkontroluj `node --version`, `npm --version`, `rustc --version` a `cargo --version`. Node 22 odpovídá současnému GitHub release workflow; Rust v cílových chrootech musí být dost nový pro verze uvedené v `Cargo.lock`.

## 2. Registrace a vytvoření projektů

1. Na [accounts.fedoraproject.org](https://accounts.fedoraproject.org/) vytvoř Fedora Account, potvrď registraci a přihlas se. Přihlašovací údaje ani API tokeny nevkládej do repozitáře.
2. Na [copr.fedorainfracloud.org](https://copr.fedorainfracloud.org/) se přihlas Fedora účtem.
3. V **My projects → New Project** vytvoř nejprve například `penguindb-testing`. Jméno vlastníka je tvé **Fedora username**, nemusí být stejné jako GitHub username. Projekt je veřejný hned od prvního uploadu.
4. Vyber dostupné, stále podporované **Fedora x86_64 chrooty**, pro které budeš balíček opravdu testovat. Ověř aktuální nabídku v COPR; nepředpokládej, že konkrétní verze Fedory bude stále podporovaná. Nepřidávej EPEL ani jiné distribuce bez samostatného testu.
5. Vyplň popis (např. „PenguinDB Desktop, Linux gaming compatibility companion“) a instrukce k instalaci. V nastavení nemusíš přidávat externí repozitáře. Projekt vytvoř. Rust build je náročný na čas i paměť; pokud COPR umožňuje nastavit paměť buildu, zvol 4 GB a sleduj případné chyby způsobené nedostatkem paměti.
6. Po úspěšném testu stejným způsobem vytvoř produkční projekt `penguindb`. Testovací projekt není schvalovací fronta pro produkční: build v každém projektu samostatně zveřejňuje výsledky.

Podrobnosti a obrázky: [COPR tutorial](https://docs.copr.fedorainfracloud.org/screenshots_tutorial.html).

## 3. Připrav vydání aplikace

1. Prohlédni změny v repozitáři, včetně tohoto návodu, spec šablony a `src-tauri/Cargo.lock`, a commitni je. Lockfile musí být součástí tagu. Zkontroluj také, že v tagu nejsou soukromé či citlivé soubory: `git ls-tree -r --name-only HEAD`. SRPM obsahuje soubory z Git archivu tagu, nikoli necommitované úpravy.
   Před zveřejněním repozitáře a každým releasem proveď také kontrolu historie podle části 10.
2. Zvol novou verzi. Při standardním release v čistém stromu spusť například:

   ```bash
   make release V=0.2.2
   ```

   Skript změní verze, aktualizuje Cargo lockfile, vytvoří commit a tag `v0.2.2` a pushne je na GitHub. Tím spustí **GitHub release workflow aplikace** a, pokud jsi jej podle části 9 povolil, také zveřejnění zdrojů a build v COPR. Pro první kontrolu nech automatizaci vypnutou. Neopakuj již existující tag a nezměň publikovaný tag dodatečně.
3. Ve workflow na GitHubu ověř, že sestavení a publikace aplikace uspěly. Při chybě problém oprav a připrav novou verzi/tag.

Použít lze i již existující tag, **jen pokud už obsahuje všechny COPR soubory a lockfile**. Starší tagy je po této změně automaticky nezískají.

## 4. Vytvoř SRPM lokálně

V kořeni klonu nahraď `0.2.2` skutečnou verzí tagu:

```bash
mkdir -p "$HOME/penguindb-copr"
./scripts/copr-srpm.sh v0.2.2 "$HOME/penguindb-copr"
ls -lh "$HOME/penguindb-copr/penguin-db-0.2.2-1.src.rpm"
rpm -qip "$HOME/penguindb-copr/penguin-db-0.2.2-1.src.rpm"
rpm -qlp "$HOME/penguindb-copr/penguin-db-0.2.2-1.src.rpm"
```

Skript ověří shodu tagu a verzí, ze **zadaného tagu** vytvoří archiv zdrojů, stáhne npm závislosti do nové cache, přibalí zamčené Cargo závislosti pomocí `cargo vendor --locked` a sestaví SRPM. Nepřepisuje již existující výstupní soubor. Při opakování zvol jinou výstupní složku nebo po kontrole konkrétní starý výstup přesuň. Selhání stahování nebo neúplný lockfile je nutné opravit, neignorovat.

RPM build používá jednu Cargo úlohu a kvůli paměťové náročnosti vypíná Rust debuginfo; samostatné debug RPM se nevytváří. První sestavení může být dlouhé, i když se zdánlivě zastaví na jedné knihovně.

`rpm -qlp` ukáže soubory uvnitř SRPM, zejména archiv zdrojů; **neprohlédne však automaticky jeho vnitřek**. Pro kontrolu jej rozbal do nového prázdného adresáře:

```bash
mkdir -p "$HOME/penguindb-copr-inspect"
cd "$HOME/penguindb-copr-inspect"
rpm2cpio "$HOME/penguindb-copr/penguin-db-0.2.2-1.src.rpm" | cpio -idmv
tar -tzf penguindb-0.2.2.tar.gz | less
tar -xzf penguindb-0.2.2.tar.gz
```

Zkontroluj veškerý obsah včetně `penguindb-0.2.2/.npm-cache` a `penguindb-0.2.2/src-tauri/vendor`, licence jednotlivých závislostí a případné citlivé informace. SRPM je kompletní veřejný zdrojový balíček, nikoli jen aplikací vytvořené binární RPM. Po kontrole se vrať do klonu desktopového repozitáře.

Pro výchozí přehled deklarací Rust závislostí můžeš v rozbaleném archivu použít:

```bash
cd "$HOME/penguindb-copr-inspect/penguindb-0.2.2/src-tauri"
cargo metadata --locked --offline --format-version 1 |
  python3 -c 'import json,sys; p=json.load(sys.stdin)["packages"]; print("\n".join(sorted("%s %s: %s" % (x["name"], x["version"], x.get("license")) for x in p)))'
```

Tento seznam je pouze pomůcka: deklarace nenahrazují přečtení licenčních souborů ani kontrolu přibalených C zdrojů, npm balíčků, fontů a obsahu samotné aplikace. Npm balíčky lze v rozbaleném archivu obnovit bez sítě pomocí `npm ci --offline --cache "$PWD/.npm-cache"` z jeho kořene a jejich licence prohlédnout v `node_modules`. Než vydáš RPM, ověř, že hodnota `License` ve specu odpovídá výslednému balíčku. Vyžaduje-li kontrola úpravy zdrojů nebo specu, vytvoř nový commit, tag a SRPM.

## 5. Lokální kontrola před uploadem

Sestavení v Mock ověří build v čistém Fedora buildrootu. Mock vyžaduje příslušná oprávnění a konfiguraci podle [oficiálního návodu](https://rpm-software-management.github.io/mock/); používej jej pouze pro důvěryhodné zdroje.

```bash
mock -r fedora-44-x86_64 --rebuild "$HOME/penguindb-copr/penguin-db-0.2.2-1.src.rpm"
```

`fedora-44-x86_64` je pouze příklad: použij nainstalovaný Mock config a skutečný cílový chroot. Sestav pro každou podporovanou Fedoru. Výsledek a logy Mock vypíše na konci; případné chybějící build závislosti nebo nedostatečnou verzi Rust/Node oprav před uploadem. Pak ověř jméno, závislosti a obsah binárního RPM:

```bash
rpm -qip /cesta/k/vyslednemu/penguin-db-0.2.2-1.fc44.x86_64.rpm
rpm -qpR /cesta/k/vyslednemu/penguin-db-0.2.2-1.fc44.x86_64.rpm
rpm -qlp /cesta/k/vyslednemu/penguin-db-0.2.2-1.fc44.x86_64.rpm
```

Soubor a verze v cestě jsou příklady; skutečné jméno najdeš ve výstupu Mocku. Ověř instalaci, spuštění, ikonu, propojení launcherů a odinstalaci v testovací Fedoře. Ověř i upgrade z dřívějšího oficiálního RPM; pokud DNF hlásí konflikty či stejnou verzi, nevnucuj instalaci silou.

## 6. Nahraj do testovacího COPR

Nejjednodušší je web:

1. V testovacím projektu otevři **Builds → New Build**.
2. Vyber **Direct Upload**, zvol vytvořený `.src.rpm` a spusť build. Tím odesíláš a zveřejňuješ zdroje.
3. V detailu buildu sleduj každý zvolený chroot, jeho stav a logy (`builder-live.log`, `build.log`, `root.log`). Úspěch jednoho chrootu neznamená úspěch ostatních.
4. Jestliže build neprojde, oprav problém v repozitáři, připrav nové vydání/tag a nový SRPM. Opakované sestavení změněného obsahu pod stejnou verzí a release může vést ke kolizím či cache starých souborů.

Případně nainstaluj `sudo dnf install copr-cli`, na [stránce API](https://copr.fedorainfracloud.org/api/) získej vlastní konfiguraci a bezpečně ji ulož do `~/.config/copr` podle instrukcí na stránce. Soubor chraň např. `chmod 600 ~/.config/copr`; nesdílej jej a nedávej jej do Gitu ani terminálových logů. Poté:

```bash
copr-cli build penguindb-testing "$HOME/penguindb-copr/penguin-db-0.2.2-1.src.rpm"
```

`penguindb-testing` je název projektu ve **tvém** COPR účtu. CLI vypíše odkaz na build. Podrobnosti viz [COPR quick start](https://docs.copr.fedorainfracloud.org/user_documentation.html#quick-start).

## 7. Ověř testovací instalaci

Na testovacím x86_64 systému s podporovanou Fedorou použij skutečné Fedora username:

```bash
sudo dnf copr enable FEDORA_USERNAME/penguindb-testing
sudo dnf install penguin-db
rpm -qi penguin-db
penguindb-desktop
```

Při potvrzení importu klíče zkontroluj jeho fingerprint proti stránce projektu COPR. V aplikaci ověř zobrazenou verzi, spuštění, integraci launcherů a že u verze vidíš **DNF updates**, nikoli instalaci aktualizace přímo v aplikaci. Vydáním další verze otestuj `sudo dnf upgrade penguin-db`; následně otestuj `sudo dnf remove penguin-db`. Před použitím produkčního repozitáře testovací vypni: `sudo dnf copr disable FEDORA_USERNAME/penguindb-testing`.

Pro čistý test je vhodný virtuální počítač se snapshotem. COPR balíček má stejný název `penguin-db` jako dosavadní Tauri RPM; ověř přechod ze skutečné předchozí verze pomocí DNF, včetně vlastnictví souborů. AppImage a Flatpak jsou samostatné instalace a mohou se zobrazit vedle RPM.

## 8. Skutečné vydání

Po úspěšném testu nahraj **stejný zkontrolovaný SRPM** do produkčního projektu `penguindb` přes web nebo:

```bash
copr-cli build penguindb "$HOME/penguindb-copr/penguin-db-0.2.2-1.src.rpm"
```

1. Vyčkej na úspěch všech požadovaných chrootů. COPR výsledky zveřejňuje po úspěšném buildu; nejde o neveřejný draft.
2. V čisté Fedoře povol `FEDORA_USERNAME/penguindb` a opakuj instalační a funkční kontrolu. Používej klíč produkčního projektu, ne testovacího.
3. Teprve poté zveřejni uživatelům skutečný název repozitáře a tyto příkazy:

   ```bash
   sudo dnf copr enable FEDORA_USERNAME/penguindb
   sudo dnf install penguin-db
   ```

   `FEDORA_USERNAME` nahraď svým skutečným účtem. Aktualizace pak probíhají standardně přes `sudo dnf upgrade` nebo grafického správce balíčků. Aplikace instalovaná z COPR neprovádí vlastní in-place update.
4. Pro ruční vydávání u každé další verze opakuj kroky 3–8. Volitelné automatické vydávání dalších verzí popisuje následující část. GitHub release a COPR jsou dva nezávislé distribuční kanály.

Při problémech čti logy konkrétního chrootu; [reprodukce COPR buildu](https://docs.copr.fedorainfracloud.org/user_documentation/reproducing_builds.html) popisuje příkaz z `builder-live.log`. Po migraci na Pulp může COPR uchovávat jen omezený počet starších úspěšných verzí; viz [COPR FAQ](https://docs.copr.fedorainfracloud.org/user_documentation.html#faq). Zálohuj si proto vlastní release artefakty a SRPM podle potřeby.

## 9. Volitelné automatické vydávání z GitHub Actions

Automatizaci zapni **až po kontrole zdrojů a licencí a úspěšném ručním testu** v Mocku i COPR. Veřejný GitHub repozitář není potřeba, ale SRPM odeslaný do COPR je vždy veřejný. Samostatně zkontroluj také historii commitů a případné klíče, než bys změnil viditelnost GitHub repozitáře.

1. Přihlas se do COPR a otevři [stránku API](https://copr.fedorainfracloud.org/api/). Zkopíruj celý vygenerovaný konfigurační soubor pro `~/.config/copr`, včetně hlavičky a všech řádků; nestačí samotný token. Zacházej s ním jako s heslem.
2. Na GitHubu otevři **Settings → Secrets and variables → Actions → Secrets → New repository secret**. Vytvoř `COPR_CONFIG` a vlož celý obsah konfigurace. Nezapisuj jej do repozitáře, logů, screenshotů ani chatu. Účet musí mít právo spouštět build v cílovém projektu.
3. Na záložce **Variables** vytvoř `COPR_PROJECT` ve tvaru `FEDORA_USERNAME/penguindb-testing`, s vlastním Fedora uživatelským jménem a názvem testovacího projektu. Pro skupinu lze použít `@GROUP/PROJECT`. Nejde o GitHub username.
4. Až budeš připraven zveřejnit obsah příštího tagu, vytvoř proměnnou `COPR_ENABLED` s přesnou hodnotou `true`. Chybějící proměnná nebo `false` publikování vypne; jiná hodnota způsobí chybu. Pokud `COPR_ENABLED=true` a chybí konfigurace nebo platný název projektu, job skončí chybou bez uploadu.
5. Commitni změny včetně workflow, spec šablony, skriptu a lockfile a vytvoř nový release pomocí `make release V=...`. Job **Fedora COPR** se spustí pouze při pushi tagu `v...` a po úspěchu jobu `linux`. Z tagu vytvoří SRPM, odešle ho do zvoleného projektu a pomocí `copr-cli` sleduje build; selhání nebo zrušení buildu označí job jako neúspěšný. Manuální `workflow_dispatch` COPR upload nespouští.
6. V **Actions → Release → Fedora COPR** sleduj výpis s odkazem a ID buildu. Výsledek každého očekávaného chrootu zkontroluj také přímo v COPR; `copr-cli` považuje stav `skipped` za dokončený. Ověř instalaci, aktualizaci a funkčnost podle části 7.
7. Po úspěšném testu změň `COPR_PROJECT` na `FEDORA_USERNAME/penguindb`. Další nový tag bude cílit do produkce. Změna proměnné sama o sobě již proběhlý build do produkce nepřesune.

GitHub job má limit 6 hodin. Pokud vyprší nebo workflow zrušíš po odeslání, COPR může pokračovat samostatně: před opakováním zkontroluj stav a build ID v COPR, aby nevznikl duplicitní build téže verze. GitHub release se publikuje nezávisle; chyba COPR jej automaticky nestáhne. Pokud konfiguraci později vypneš nebo změníš, již běžící job se tím nezastaví.

Přístupový token pravidelně kontroluj a při podezření na únik jej v COPR zneplatni a v GitHub Secrets nahraď. Workflow nepoužívá COPR webhook ani neukládá SRPM jako GitHub artifact; zveřejnění proběhne odesláním do COPR.

## 10. Kontrola klíčů a tokenů v historii

Release workflow před sestavením automaticky spustí Gitleaks nad dostupnou historií větví a tagů. Při nálezu nebo chybě kontroly zastaví celé vydání včetně GitHub release a COPR. Ve výpisu uvádí pouze pravidlo, soubor, řádek a commit, nikoli hodnotu nálezu. Gitleaks kontroluje data lokálně a neposílá obsah repozitáře externí službě.

Před změnou viditelnosti repozitáře kontrolu proveď i lokálně z úplného klonu s aktuálními větvemi a tagy. Potřebuješ Git, Python 3 a [Gitleaks](https://github.com/gitleaks/gitleaks#installing) v `PATH`; workflow používá verzi 8.30.1:

```bash
git fetch --tags origin
bash scripts/check-secrets.sh
```

Skript odmítne mělký klon. Kontroluje dostupné lokální a vzdálené větve, tagy a `HEAD`, ne pomocné reference nástrojů. Ověř také, zda máš stažené všechny větve a tagy, které budou veřejné. Skener neprochází automaticky skryté reference GitHubu (např. pull requesty), Git LFS objekty ani všechny binární soubory či archivované závislosti; ty je třeba prověřit zvlášť. Samotná kontrola nenahrazuje ruční audit ani nezaručuje, že v historii nejsou další tajemství.

Při nálezu nejprve ověř, zda jde o skutečný údaj. Skutečné klíče a tokeny ihned zneplatni a nahraď u poskytovatele; pouhé smazání souboru v novém commitu je z historie neodstraní. Nezveřejňuj repozitář, dokud historie a další veřejné reference nejsou vyčištěné. Přepis historie a zásahy do již publikovaných tagů vyžadují zvláštní koordinaci s ostatními; postupuj podle [návodu GitHubu k odstranění citlivých dat](https://docs.github.com/en/authentication/keeping-your-account-and-data-secure/removing-sensitive-data-from-a-repository). Falešné poplachy nejprve ručně ověř; plošné potlačení nálezů nedoporučujeme.
