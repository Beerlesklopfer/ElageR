CREATE TABLE param (
ID INTEGER NOT NULL PRIMARY KEY,
ParNr INTEGER ,
ParName VARCHAR(40),
Land VARCHAR(5),
ValInt INTEGER,
ValFloat REAL,
ValText VARCHAR(250),
AendDatum DATETIME
, ValMemo TEXT, IDGUID CHAR(38), IDGUIDT DOUBLE, Geloescht INTEGER);
CREATE TABLE historie (
ID INTEGER NOT NULL PRIMARY KEY,
Projekt_ID INTEGER,
Foto_ID INTEGER,
Datum DATE,
Projekt VARCHAR(100),
Bezeichnung VARCHAR(100) NOT NULL,
Beschreibung TEXT,
Version VARCHAR(30),
Kennz INTEGER,
Aufwand REAL,
Handbuch VARCHAR(250),
AendDatum DATETIME
, Status INTEGER, FStatus INTEGER, SNr VARCHAR(40), GNr VARCHAR(40), FDatum DATE, FVersion VARCHAR(30), Adr_ID INTEGER, ProjektPos_ID INTEGER, Kosten_ID INTEGER, Vorgehen INTEGER, KundeBes TEXT, RepNr VARCHAR(50), RepFehler VARCHAR(50), RepBes TEXT, Abrechnung INTEGER, AdrK_ID INTEGER, GPreis DOUBLE, Info VARCHAR(255), IDGUID CHAR(38), IDGUIDT DOUBLE, Geloescht INTEGER, Projekteinzel_ID INTEGER);
CREATE TABLE kiste (
ID INTEGER NOT NULL PRIMARY KEY,
Foto_ID INTEGER,
Bezeichnung VARCHAR(100) NOT NULL,
Nummer INTEGER,
PosX INTEGER,
PosY INTEGER,
Lagerort VARCHAR(100),
Groesse VARCHAR(100),
Bemerkung TEXT,
Handbuch VARCHAR(250),
ParEtikett VARCHAR(150),
AendDatum DATETIME
, Info VARCHAR(255), Barcode VARCHAR(30), IDGUID CHAR(38), IDGUIDT DOUBLE, Geloescht INTEGER, ID_ID INTEGER, Status INTEGER);
CREATE TABLE wissen (
ID INTEGER NOT NULL PRIMARY KEY,
Foto_ID INTEGER,
Bezeichnung VARCHAR(100) NOT NULL,
Beschreibung TEXT,
Thema VARCHAR(200),
Status INTEGER,
OptA INTEGER,
OptB INTEGER,
OptC INTEGER,
Info VARCHAR(255),
Kennz INTEGER,
Handbuch VARCHAR(250),
AendDatum DATETIME
, Bemerkung TEXT, IDGUID CHAR(38), IDGUIDT DOUBLE, Geloescht INTEGER, TecData JSON);
CREATE TABLE adr (
ID INTEGER NOT NULL PRIMARY KEY,
ID_ID INTEGER,
Foto_ID INTEGER,
Bezeichnung VARCHAR(100) NOT NULL,
Firma VARCHAR(50),
Strasse VARCHAR(50),
PLZ VARCHAR(15),
Ort VARCHAR(50),
Land VARCHAR(50),
Name VARCHAR(50),
Telefon VARCHAR(50),
Telefon2 VARCHAR(50),
Mobil VARCHAR(50),
Fax VARCHAR(50),
EMail VARCHAR(50),
EMail2 VARCHAR(50),
Internet VARCHAR(250),
KundNr VARCHAR(30),
Login VARCHAR(50),
Passwort VARCHAR(50),
UsSTID VARCHAR(25),
GebDatum DATE,
Bank VARCHAR(40),
BLZ VARCHAR(40),
Konto VARCHAR(40),
SWIFT VARCHAR(40),
IBAN VARCHAR(40),
Lieferant INTEGER,
Hersteller INTEGER,
Privat INTEGER,
Gesperrt INTEGER,
Handbuch VARCHAR(250),
Info VARCHAR(255),
Bemerkung TEXT,
AendDatum DATETIME
, Projekt INTEGER, OptZ INTEGER, OptQ INTEGER, Bewertung INTEGER, BewDatum DATE, UpdateDatum DATE, Rabatt DOUBLE, WLanSSID VARCHAR(50), WLanPasswort VARCHAR(50), Skype VARCHAR(50), Facebook VARCHAR(50), Kunde INTEGER, KontaktArt INTEGER, IDGUID CHAR(38), IDGUIDT DOUBLE, Geloescht INTEGER, ZNummer VARCHAR(50), ZType VARCHAR(50), EPreis DOUBLE, VPreis DOUBLE, TecData JSON, Status INTEGER
 NOT NULL
DEFAULT 0);
CREATE TABLE bauteil (
ID INTEGER NOT NULL PRIMARY KEY,
tree_typ_ID INTEGER NOT NULL,
Foto_ID INTEGER,
Bezeichnung VARCHAR(100) NOT NULL,
Beschreibung TEXT,
Handbuch VARCHAR(250),
Library VARCHAR(70),
Kennz INTEGER,
Info VARCHAR(255),
AendDatum DATETIME
, IDGUID CHAR(38), IDGUIDT DOUBLE, Geloescht INTEGER, LibraryRef VARCHAR(70));
CREATE TABLE foto (
ID INTEGER NOT NULL PRIMARY KEY,
ID_ID INTEGER,
Bezeichnung VARCHAR(100),
Tabelle VARCHAR(30),
BildTyp VARCHAR(10) NOT NULL,
Bild BLOB,
BildDatei VARCHAR(255),
AendDatum DATETIME
, PosX0 INTEGER, PosY0 INTEGER, PosXFak DOUBLE, PosYFak DOUBLE, PosTop INTEGER, IDGUID CHAR(38), IDGUIDT DOUBLE, Geloescht INTEGER, PosX1 INTEGER, PosY1 INTEGER);
CREATE TABLE gehause (
ID INTEGER NOT NULL PRIMARY KEY,
Foto_ID INTEGER,
Bezeichnung VARCHAR(100) NOT NULL,
Typ VARCHAR(50),
Normbez VARCHAR(50),
Herstellerbez VARCHAR(50),
Library VARCHAR(70),
Pins INTEGER,
Raster DOUBLE,
Bemerkung TEXT,
Handbuch VARCHAR(250),
Info VARCHAR(255),
SMD INTEGER,
AendDatum DATETIME
, Gewicht DOUBLE, IDGUID CHAR(38), IDGUIDT DOUBLE, Geloescht INTEGER, LibraryRef JSON, Status INTEGER
 NOT NULL
DEFAULT 0, TecData JSON, VersatzX DOUBLE, VersatzY DOUBLE, VersatzZ DOUBLE, VersatzRZ DOUBLE);
CREATE TABLE kosten (
ID INTEGER NOT NULL PRIMARY KEY,
Projekt_ID INTEGER,
Adr_ID INTEGER,
AdrK_ID INTEGER,
Foto_ID INTEGER,
Bezeichnung VARCHAR(100) NOT NULL,
Beschreibung TEXT,
Status INTEGER,
Auftrag VARCHAR(50),
Bestellnr VARCHAR(50),
GPreis DOUBLE,
DAngebot DATE,
DGueltig DATE,
DLief DATE,
DAbnahme DATE,
Info VARCHAR(255),
AendDatum DATETIME
, Rabatt DOUBLE, IDGUID CHAR(38), IDGUIDT DOUBLE, Geloescht INTEGER, Handbuch VARCHAR(250));
CREATE TABLE doku (
ID INTEGER NOT NULL PRIMARY KEY,
IDGUID VARCHAR(38),
IDGUIDT DOUBLE,
ID_ID_Version INTEGER,
Foto_ID INTEGER,
Bezeichnung VARCHAR(100) NOT NULL,
KurzBez VARCHAR(30),
Thema VARCHAR(200),
Status INTEGER,
Datum DATE,
Version VARCHAR(30),
Revision VARCHAR(30),
Bearbeiter VARCHAR(50),
Handbuch VARCHAR(250),
HandbuchPDF VARCHAR(250),
DirZiel VARCHAR(250),
Bemerkung TEXT,
Info VARCHAR(255),
Archiv INTEGER,
Nr INTEGER,
AutoNr INTEGER,
Kennz INTEGER,
OptA INTEGER,
OptB INTEGER,
OptC INTEGER,
Geloescht INTEGER,
AendDatum DATETIME
);
CREATE TABLE bauteilverwandt (
ID INTEGER NOT NULL PRIMARY KEY,
IDGUID VARCHAR(38),
IDGUIDT DOUBLE,
Bezeichnung VARCHAR(100) NOT NULL,
AendDatum DATETIME
);
CREATE TABLE bauteilkiste (
ID INTEGER NOT NULL PRIMARY KEY,
IDGUID VARCHAR(38),
IDGUIDT DOUBLE,
Bauteil_ID INTEGER NOT NULL,
BauteilVariante_ID INTEGER NOT NULL,
Kiste_ID INTEGER,
Foto_ID INTEGER,
Projekt_ID INTEGER,
Bezeichnung VARCHAR(100),
Menge DOUBLE,
MengeRes DOUBLE,
MengeV DOUBLE,
MengeMin DOUBLE,
Status INTEGER NOT NULL DEFAULT 0,
ReserviertD DATE,
Haltbar DATE,
Lagernr VARCHAR(40),
LagerPosX INTEGER,
LagerPosY INTEGER,
LagerPosZ INTEGER,
BWare INTEGER,
Bemerkung TEXT,
Handbuch VARCHAR(250),
Kennz INTEGER,
Info VARCHAR(255),
Gewicht DOUBLE,
Barcode VARCHAR(30),
Geloescht INTEGER,
AendDatum DATETIME
, Einzel INTEGER);
CREATE TABLE opl (
ID INTEGER NOT NULL PRIMARY KEY,
IDGUID VARCHAR(38),
IDGUIDT DOUBLE,
ID_ID INTEGER,
Projekt_ID INTEGER,
ProjektPos_ID INTEGER,
Kosten_ID INTEGER,
Foto_ID INTEGER,
Adr_ID INTEGER,
AdrK_ID INTEGER,
Nummer INTEGER,
Bezeichnung VARCHAR(100) NOT NULL,
Datum DATE,
Beschreibung TEXT,
Version VARCHAR(30),
Status INTEGER,
BStatus INTEGER,
BFortschritt DOUBLE,
Bearbeiter VARCHAR(200),
Termin DATE,
FVersion VARCHAR(30),
FDatum DATE,
Kennz INTEGER,
Aufwand DOUBLE,
Vorgehen Integer,
Abrechnung Integer,
Handbuch VARCHAR(250),
Info VARCHAR(255),
HinweisBes TEXT,
FertigBes TEXT,
Geloescht INTEGER,
AendDatum DATETIME
);
CREATE TABLE bauteiladr (
   `ID` INTEGER NOT NULL PRIMARY KEY,
   `Bauteil_ID` INTEGER NOT NULL,
   `Adr_ID` INTEGER NOT NULL,
`BauteilVariante_ID` INTEGER,
   `Foto_ID` INTEGER,
   `BestellNr` VARCHAR(50),
   `EPreis` DOUBLE,
   `EPMenge` INTEGER,
  `VPEMenge` DOUBLE,
   `Bemerkung` TEXT,
   `AendDatum` DATETIME ,
 `DivMenge` DOUBLE,
 `Rabatt` DOUBLE,
 `IDGUID` CHAR(38),
 `IDGUIDT` DOUBLE,
 `Geloescht` INTEGER,
 `EPreisM` DOUBLE,
 MengeEP DOUBLE, WDatum DATE);
CREATE TABLE bauteilbewegung (
   `ID` INTEGER NOT NULL PRIMARY KEY,
   `Bauteil_ID` INTEGER NOT NULL,
`BauteilVariante_ID` INTEGER NOT NULL,
   `Bestellen_ID` INTEGER,
   `Projekt_ID` INTEGER,
   `ProjektPos_ID` INTEGER,
   `UserName` VARCHAR(50),
   `ComputerName` VARCHAR(50),
   `Grund` VARCHAR(200),
  `PMMenge` DOUBLE,
 `Menge` DOUBLE,
   `Datum` DATETIME,
 `AendDatum` DATETIME ,
 `IDGUID` CHAR(38),
 `IDGUIDT` DOUBLE,
 Geloescht INTEGER, BauteilKiste_ID INTEGER, Fracht VARCHAR(50), EPreis DOUBLE);
CREATE TABLE bestellen (
       `ID` INTEGER NOT NULL PRIMARY KEY,
       `Bauteil_ID` INTEGER,
`BauteilVariante_ID` INTEGER,
       `Foto_ID` INTEGER,
       `Projekt_ID` INTEGER,
       `Bezeichnung` VARCHAR(100),
       `Auftrag` VARCHAR(50),
      `Menge` DOUBLE,
       `Status` INTEGER,
       `SDatum` DATE,
       `Termin1` DATE,
       `Termin2` DATE,
       `Archiv` INTEGER,
       `Bemerkung` TEXT,
       `Handbuch` VARCHAR(250),
       `Info` VARCHAR(255),
       `UseLief12` INTEGER,
     `Lief_MengeVPE` DOUBLE,
    `Lief_MengeVPESum` DOUBLE,
   `Lager_MengeVPESum` DOUBLE,
       `Lief1_Adr_ID` INTEGER,
       `Lief1_BauteilAdr_ID` INTEGER,
       `Lief1_BestellNr` VARCHAR(50),
  `Lief1_MengeVPE` DOUBLE,
       `Lief1_EPreis` DOUBLE,
       `Lief1_GPreis` DOUBLE,
       `Lief2_Adr_ID` INTEGER,
       `Lief2_BauteilAdr_ID` INTEGER,
       `Lief2_BestellNr` VARCHAR(50),
 `Lief2_MengeVPE` DOUBLE,
       `Lief2_EPreis` DOUBLE,
       `Lief2_GPreis` DOUBLE,
       `AendDatum` DATETIME ,
       `Lief1_Rabatt` DOUBLE,
       `Lief2_Rabatt` DOUBLE,
       `Kennz` INTEGER,
       `Prio` INTEGER,
       `OptA` INTEGER,
       `OptB` INTEGER,
 `OptC` INTEGER,
 `IDGUID` CHAR(38),
 `IDGUIDT` DOUBLE,
 Geloescht INTEGER, BauteilKiste_ID INTEGER, Fracht VARCHAR(50));
CREATE TABLE projekt (
 `ID` INTEGER NOT NULL PRIMARY KEY,
 `ID_ID` INTEGER,
 `Foto_ID` INTEGER,
 `Bauteil_ID` INTEGER,
`BauteilVariante_ID` INTEGER,
 `Adr_ID` INTEGER,
 `Bezeichnung` VARCHAR(100) NOT NULL ,
 `Beschreibung` TEXT,
 `Kennz` INTEGER,
 `MengeFertig` INTEGER,
 `MengeOffen` INTEGER,
 `VPreis` DOUBLE,
 `Termin` DATE,
 `Handbuch` VARCHAR(250),
 `OptA` INTEGER,
 `OptB` INTEGER,
 `OptC` INTEGER,
 `Variante` VARCHAR(200),
 `AendDatum` DATETIME ,
 `Wartung` DATE,
 `Intervall` VARCHAR(40),
 `SNr` VARCHAR(40),
 `Auftrag` VARCHAR(50),
 `Info` VARCHAR(255),
 `ID_ID_Version` INTEGER,
 `ProjektVersion_ID` INTEGER,
 `Typ` INTEGER,
 `VersionTyp` INTEGER,
 `IDGUID` CHAR(38),
 `IDGUIDT` DOUBLE,
 Geloescht INTEGER, Kiste_ID INTEGER, BKiste_ID INTEGER, BKisteStatus INTEGER, TecData JSON, Status INTEGER
DEFAULT 0);
CREATE TABLE projektpos (
  `ID` INTEGER NOT NULL PRIMARY KEY,
  `Projekt_ID` INTEGER NOT NULL ,
  `Bauteil_ID` INTEGER,
`BauteilVariante_ID` INTEGER,
  `Foto_ID` INTEGER,
  `Bezeichnung` VARCHAR(100),
  `ArtikelNr` VARCHAR(40),
  `Bemerkung` TEXT,
  `Symbol` VARCHAR(50),
  `Wert` VARCHAR(50),
  `Gehause` VARCHAR(50),
 `Menge` DOUBLE,
  `EPreis` DOUBLE,
  `GPreis` DOUBLE,
  `Kennz` INTEGER,
  `Variante` VARCHAR(50),
  `PosX` DOUBLE,
  `PosY` DOUBLE,
  `PosZ` DOUBLE,
  `PosR` DOUBLE,
  `Top` INTEGER,
  `SMD` INTEGER,
  `Status` INTEGER,
  `Barcode` VARCHAR(30),
  `Handbuch` VARCHAR(250),
  `Info` VARCHAR(255),
  `AendDatum` DATETIME ,
  `Art` INTEGER,
  `SNr` VARCHAR(40),
  `Druck` INTEGER,
 `Rabatt` DOUBLE,
 `ID_ID_Version` INTEGER,
 `ProjektVersion_ID` INTEGER,
 `Geloescht` INTEGER,
 `ID_ID` INTEGER,
 `Projekt_Pos_ID` INTEGER,
 `IDGUID` CHAR(38),
 `IDGUIDT` DOUBLE,
 Verwandt INTEGER  NOT NULL DEFAULT 1);
CREATE TABLE projektversion (
 `ID` INTEGER NOT NULL PRIMARY KEY,
 `IDGUID` VARCHAR(38),
 `IDGUIDT` DOUBLE,
 `ID_ID` INTEGER,
 `Foto_ID` INTEGER,
 `Projekt_ID` INTEGER,
 `Bauteil_ID` INTEGER,
`BauteilVariante_ID` INTEGER,
 `Datum` DATE,
 `Version` VARCHAR(30),
 `Revision` VARCHAR(30),
 `Status` INTEGER,
 `Bezeichnung` VARCHAR(100) NOT NULL,
 `Beschreibung` TEXT,
 `Bearbeiter` VARCHAR(50),
 `Pruefer` VARCHAR(50),
 `PrueferD` DATE,
 `Freigeber` VARCHAR(50),
 `FreigeberD` DATE,
 `MengeFertig` DOUBLE,
 `MengeOffen` DOUBLE,
 `VPreis` DOUBLE,
 `Handbuch` VARCHAR(250),
 `Info` VARCHAR(255),
 `Auftrag` VARCHAR(50),
 `Termin` DATE,
 `SNr` VARCHAR(40),
 `ArtikelNr` VARCHAR(40),
 `ArtikelNr2` VARCHAR(40),
 `Barcode` VARCHAR(30),
 `OptA` INTEGER,
 `OptB` INTEGER,
 `OptC` INTEGER,
 `Kennz` INTEGER,
 `Geloescht` INTEGER,
 AendDatum DATETIME );
CREATE TABLE projektdoku (
 `ID` INTEGER NOT NULL PRIMARY KEY,
 `IDGUID` VARCHAR(38),
 `IDGUIDT` DOUBLE,
 `ID_ID_Version` INTEGER,
 `Projekt_ID` INTEGER,
 `ProjektVersion_ID` INTEGER,
 `Doku_ID` INTEGER,
 `Foto_ID` INTEGER,
 `Bauteil_ID` INTEGER,
`BauteilVariante_ID` INTEGER,
 `Bezeichnung` VARCHAR(100) NOT NULL,
 `KurzBez` VARCHAR(30),
 `Thema` VARCHAR(200),
 `Status` INTEGER,
 `Datum` DATE,
 `Version` VARCHAR(30),
 `Revision` VARCHAR(30),
 `Bearbeiter` VARCHAR(50),
 `Handbuch` VARCHAR(250),
 `HandbuchPDF` VARCHAR(250),
 `Bemerkung` TEXT,
 `Info` VARCHAR(255),
 `QuelleDoku` INTEGER,
 `Nr` INTEGER,
 `AutoNr` INTEGER,
 `Kennz` INTEGER,
 `OptA` INTEGER,
 `OptB` INTEGER,
 `OptC` INTEGER,
 `Geloescht` INTEGER,
 AendDatum DATETIME );
CREATE TABLE kostenpos (
 `ID` INTEGER NOT NULL PRIMARY KEY,
 `Projekt_ID` INTEGER,
 `Kosten_ID` INTEGER NOT NULL,
 `ProjektPos_ID` INTEGER,
 `Bauteil_ID` INTEGER,
`BauteilVariante_ID` INTEGER,
 `Foto_ID` INTEGER,
 `Nr` INTEGER,
 `Bezeichnung` VARCHAR(100) NOT NULL,
 `Beschreibung` TEXT,
 `Status` INTEGER,
 `Menge` DOUBLE,
 `VPreis` DOUBLE,
 `VPSum` DOUBLE,
 `ArtikelNr` VARCHAR(40),
 `Barcode` VARCHAR(30),
 `Termin` DATE,
 `DLief` DATE,
 `Info` VARCHAR(255),
 `Art` INTEGER,
 `AendDatum` DATETIME ,
 `Rabatt` DOUBLE,
 `IDGUID` CHAR(38),
 `IDGUIDT` DOUBLE,
 Geloescht INTEGER, Handbuch VARCHAR(250));
CREATE TABLE tree_typ (
  `ID` INTEGER NOT NULL PRIMARY KEY,
`ID_ID` INTEGER,
  `Foto_ID` INTEGER,
  `Bezeichnung` VARCHAR(100) NOT NULL,
  `BarFormat` VARCHAR(40),
  `Bemerkung` TEXT,
  `AendDatum` DATETIME ,
  `IDGUID` CHAR(38),
  `IDGUIDT` DOUBLE,
  Geloescht INTEGER, VLibrary VARCHAR(70), VInfo VARCHAR(255), VBezKurz VARCHAR(70));
CREATE TABLE translate (
          `ID` INTEGER NOT NULL PRIMARY KEY,
          `BezName` VARCHAR(100) NOT NULL,
        `DE` TEXT,
      `EN` TEXT,
     `ES` TEXT,
    `FR` TEXT,
   `IT` TEXT,
  `NL` TEXT,
 `PL` TEXT,
`RU` TEXT,
       `DE_Waren` TEXT,
          `SWTyp` INTEGER,
          `AendDatum` DATETIME,
         `Current` TEXT,
          `IDGUID` CHAR(38),
          `IDGUIDT` DOUBLE,
          Geloescht INTEGER);
CREATE TABLE IF NOT EXISTS "bauteilvariante" (
         `ID` INTEGER NOT NULL PRIMARY KEY,
         `Bauteil_ID` INTEGER NOT NULL,
         `Gehause_ID` INTEGER,
         `Adr_ID` INTEGER,
         `Foto_ID` INTEGER,
         `Bezeichnung` VARCHAR(100),
         `ArtikelNr` VARCHAR(40),
         `SMD` INTEGER NOT NULL DEFAULT 0,
         `SMD_Text` VARCHAR(50),
         `EPreis` DOUBLE,
         `VPreis` DOUBLE,
         `BWare` INTEGER,
         `RoHS` INTEGER,
         `Bemerkung` TEXT,
         `Handbuch` VARCHAR(250),
         `Library` VARCHAR(70),
         `Kennz` INTEGER,
         `Info` VARCHAR(255),
         `Gewicht` DOUBLE,
         `Barcode` VARCHAR(30),
         `AendDatum` DATETIME ,
         `Art` INTEGER,
         `ArtikelNr2` VARCHAR(40),
         `Store` INTEGER,
      `StoreMenge` DOUBLE,
      `Einheit` VARCHAR(40),
      `MengeBestellen` DOUBLE,
      `IDGUID` CHAR(38),
      `IDGUIDT` DOUBLE,
      `Geloescht` INTEGER,
      `TecData` JSON,
      `BauteilVerwandt_ID` INTEGER,
      Pinout VARCHAR(50), ZNummer VARCHAR(50), ZHersteller VARCHAR(100), ZULand VARCHAR(50), ZURegion VARCHAR(50), BezKurz VARCHAR(70), LibraryRef VARCHAR(70), EAN VARCHAR(40), VerwandtPrio INTEGER, Status INTEGER
 NOT NULL
DEFAULT 0);
CREATE INDEX param_ParNr_IX ON param(ParNr);
CREATE INDEX kosten_Projekt_ID_IX ON kosten(Projekt_ID);
CREATE INDEX kosten_Adr_ID_IX ON kosten(Adr_ID);
CREATE UNIQUE INDEX bauteilverwandt_Bezeichnung_IX ON bauteilverwandt(Bezeichnung);
CREATE INDEX bauteilkiste_Kiste_ID_IX ON bauteilkiste(Kiste_ID);
CREATE INDEX bauteilkiste_Bauteil_ID_IX ON bauteilkiste(Bauteil_ID);
CREATE INDEX bauteilkiste_BauteilVariante_ID_IX ON bauteilkiste(BauteilVariante_ID);
CREATE INDEX bauteilkiste_Lagernr_IX ON bauteilkiste(Lagernr);
CREATE INDEX adr_ID_ID_IX ON adr(ID_ID);
CREATE INDEX adr_Foto_ID_IX ON adr(Foto_ID);
CREATE UNIQUE INDEX adr_ID_ID_Bezeichnung_IX ON adr(ID_ID,Bezeichnung);
CREATE UNIQUE INDEX bauteil_Bezeichnung_IX ON bauteil(Bezeichnung);
CREATE INDEX bauteil_tree_typ_ID_IX ON bauteil(tree_typ_ID);
CREATE INDEX bauteiladr_Bauteil_ID_IX ON bauteiladr(Bauteil_ID);
CREATE INDEX bauteiladr_Adr_ID_IX ON bauteiladr(Adr_ID);
CREATE INDEX bauteiladr_BauteilVariante_ID_IX ON bauteiladr(BauteilVariante_ID);
CREATE INDEX bauteiladr_BestellNr_IX ON bauteiladr(BestellNr);
CREATE INDEX bauteilvariante_Gehause_ID_IX ON bauteilvariante(Gehause_ID);
CREATE INDEX bauteilvariante_Bauteil_ID_IX ON bauteilvariante(Bauteil_ID);
CREATE INDEX bauteilvariante_Adr_ID_IX ON bauteilvariante(Adr_ID);
CREATE INDEX bauteilvariante_BauteilVerwandt_ID_IX ON bauteilvariante(BauteilVerwandt_ID);
CREATE INDEX bauteilvariante_SMD_Text_IX ON bauteilvariante(SMD_Text);
CREATE INDEX bauteilvariante_Barcode_IX ON bauteilvariante(Barcode);
CREATE INDEX bauteilvariante_Bezeichnung_IX ON bauteilvariante(Bezeichnung);
CREATE INDEX bauteilkiste_Projekt_ID_IX ON bauteilkiste(Projekt_ID);
CREATE INDEX bauteilbewegung_Bauteil_ID_IX ON bauteilbewegung(Bauteil_ID);
CREATE INDEX bauteilbewegung_BauteilVariante_ID_IX ON bauteilbewegung(BauteilVariante_ID);
CREATE INDEX bestellen_Bauteil_ID_IX ON bestellen(Bauteil_ID);
CREATE INDEX bestellen_BauteilVariante_ID_IX ON bestellen(BauteilVariante_ID);
CREATE INDEX bestellen_BauteilKiste_ID_IX ON bestellen(BauteilKiste_ID);
CREATE INDEX bestellen_Projekt_ID_IX ON bestellen(Projekt_ID);
CREATE INDEX bestellen_Lief1_Adr_ID_IX ON bestellen(Lief1_Adr_ID);
CREATE INDEX bestellen_Lief1_BauteilAdr_ID_IX ON bestellen(Lief1_BauteilAdr_ID);
CREATE INDEX bestellen_Lief2_Adr_ID_IX ON bestellen(Lief2_Adr_ID);
CREATE INDEX bestellen_Lief2_BauteilAdr_ID_IX ON bestellen(Lief2_BauteilAdr_ID);
CREATE INDEX bestellen_Archiv_IX ON bestellen(Archiv);
CREATE INDEX bestellen_Auftrag_IX ON bestellen(Auftrag);
CREATE UNIQUE INDEX gehause_Bezeichnung_IX ON gehause(Bezeichnung);
CREATE INDEX foto_ID_ID_IX ON foto(ID_ID);
CREATE UNIQUE INDEX kiste_Bezeichnung_IX ON kiste(Bezeichnung);
CREATE INDEX tree_typ_ID_ID_IX ON tree_typ(ID_ID);
CREATE UNIQUE INDEX tree_typ_ID_ID_Bezeichnung_IX ON tree_typ(ID_ID,Bezeichnung);
CREATE INDEX projekt_Bezeichnung_IX ON projekt(Bezeichnung);
CREATE INDEX projektpos_Projekt_ID_IX ON projektpos(Projekt_ID);
CREATE INDEX projektpos_Bauteil_ID_IX ON projektpos(Bauteil_ID);
CREATE INDEX projektpos_BauteilVariante_ID_IX ON projektpos(BauteilVariante_ID);
CREATE INDEX projektpos_Projekt_Pos_ID_IX ON projektpos(Projekt_Pos_ID);
CREATE INDEX projektversion_Projekt_ID_IX ON projektversion(Projekt_ID);
CREATE INDEX projektversion_Bauteil_ID_IX ON projektversion(Bauteil_ID);
CREATE INDEX projektversion_BauteilVariante_ID_IX ON projektversion(BauteilVariante_ID);
CREATE INDEX kosten_AdrK_ID_IX ON kosten(AdrK_ID);
CREATE UNIQUE INDEX kosten_Projekt_ID_Bezeichnung_IX ON kosten(Projekt_ID,Bezeichnung);
CREATE INDEX kostenpos_Projekt_ID_IX ON kostenpos(Projekt_ID);
CREATE INDEX kostenpos_Kosten_ID_IX ON kostenpos(Kosten_ID);
CREATE INDEX kostenpos_ProjektPos_ID_IX ON kostenpos(ProjektPos_ID);
CREATE INDEX kostenpos_Bauteil_ID_IX ON kostenpos(Bauteil_ID);
CREATE INDEX kostenpos_BauteilVariante_ID_IX ON kostenpos(BauteilVariante_ID);
CREATE INDEX projektdoku_Projekt_ID_IX ON projektdoku(Projekt_ID);
CREATE INDEX projektdoku_ProjektVersion_ID_IX ON projektdoku(ProjektVersion_ID);
CREATE INDEX projektdoku_Doku_ID_IX ON projektdoku(Doku_ID);
CREATE INDEX projektdoku_Bauteil_ID_IX ON projektdoku(Bauteil_ID);
CREATE INDEX projektdoku_BauteilVariante_ID_IX ON projektdoku(BauteilVariante_ID);
CREATE INDEX historie_Projekt_ID_IX ON historie(Projekt_ID);
CREATE INDEX historie_ProjektPos_ID_IX ON historie(ProjektPos_ID);
CREATE INDEX historie_Kosten_ID_IX ON historie(Kosten_ID);
CREATE INDEX historie_Adr_ID_IX ON historie(Adr_ID);
CREATE INDEX historie_AdrK_ID_IX ON historie(AdrK_ID);
CREATE TABLE projekteinzel (
  `ID` INTEGER NOT NULL PRIMARY KEY,
  `IDGUID` VARCHAR(38),
  `IDGUIDT` DOUBLE,
`Projekt_ID` INTEGER,
  `Bauteil_ID` INTEGER,
 `BauteilVariante_ID` INTEGER,
  `Adr_ID` INTEGER,
  `AdrK_ID` INTEGER,
  `Kosten_ID` INTEGER,
  `KostenPos_ID` INTEGER,
  `Foto_ID` INTEGER,
  `Status` INTEGER,
  `Bezeichnung` VARCHAR(100),
  `Bemerkung` TEXT,
  `Service` TEXT,
  `ServiceD` DATE,
  `Menge` DOUBLE,
  `EPreis` DOUBLE,
  `Rabatt` DOUBLE,
  `GPreis` DOUBLE,
  `Variante` VARCHAR(250),
  `ArtikelNr` VARCHAR(40),
  `Barcode` VARCHAR(30),
  `SNr` VARCHAR(40),
  `GNr` VARCHAR(40),
  `FDatum` DATE,
  `FVersion` VARCHAR(30),
  `Bearbeiter` VARCHAR(50),
  `BearbeiterD` DATE,
  `Pruefer` VARCHAR(50),
  `PrueferD` DATE,
  `DLief` DATE,
  `Handbuch` VARCHAR(250),
  `Info` VARCHAR(255),
  `Kennz` INTEGER,
  `OptA` INTEGER,
  `OptB` INTEGER,
  `OptC` INTEGER,
  `Geloescht` INTEGER,
  AendDatum DATETIME , Kiste_ID INTEGER);
CREATE TABLE storeuser (
ID INTEGER NOT NULL PRIMARY KEY,
IDGUID VARCHAR(38),
IDGUIDT DOUBLE,
ID_SERVER INTEGER NOT NULL,
UserName VARCHAR(50),
Location VARCHAR(255),
Profil TEXT,
Gewerblich INTEGER,
Status INTEGER,
Handbuch VARCHAR(250),
Info VARCHAR(255),
OptA INTEGER,
OptB INTEGER,
OptC INTEGER,
Kennz INTEGER,
Geloescht INTEGER,
AendDatum DATETIME
);
CREATE TABLE storeteile (
ID INTEGER NOT NULL PRIMARY KEY,
IDGUID VARCHAR(38),
IDGUIDT DOUBLE,
ID_SERVER INTEGER NOT NULL,
StoreUser_ID INTEGER NOT NULL,
Bauteil_ID INTEGER,
BauteilVariante_ID INTEGER,
Geloescht INTEGER,
Status INTEGER,
SucheBiete INTEGER,
Bezeichnung VARCHAR(100),
BezeichnungGL VARCHAR(100),
Gehause VARCHAR(100),
Beschreibung TEXT,
Zustand INTEGER,
Hersteller VARCHAR(100),
Menge DOUBLE,
Preis DOUBLE,
Foto BLOB,
MengeMerken DOUBLE,
Handbuch VARCHAR(250),
Info VARCHAR(255),
OptA INTEGER,
OptB INTEGER,
OptC INTEGER,
Kennz INTEGER,
AendDatum DATETIME
);
CREATE INDEX historie_Projekteinzel_ID_IX ON historie(Projekteinzel_ID);
