#ifndef Version
  #error Version is missing: ISCC /DVersion=0.1.0 /DFiles=folder /O=folder recto.iss
#endif
#ifndef Files
  #error Files is missing: the folder with recto.exe and the licences
#endif

[Setup]
AppId={{D46C1148-29BA-44BE-B5F5-015B24689F1D}
AppName=Recto
AppVersion={#Version}
AppVerName=Recto {#Version}
AppPublisher=Sunny
AppCopyright=Copyright (c) 2026 Sunny
VersionInfoVersion={#Version}
PrivilegesRequired=lowest
DefaultDirName={autopf}\Recto
DisableProgramGroupPage=yes
DisableDirPage=auto
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.18362
ChangesAssociations=yes
CloseApplications=yes
RestartApplications=no
ShowLanguageDialog=auto
WizardStyle=modern dynamic
WizardImageFile=
WizardSmallImageFile=..\icons\png\icon-60.png,..\icons\png\icon-80.png,..\icons\png\icon-96.png,..\icons\png\icon-128.png,..\icons\png\icon-256.png
SetupIconFile=..\icons\icon.ico
UninstallDisplayIcon={app}\recto.exe
UninstallDisplayName=Recto
OutputBaseFilename=Recto-{#Version}-windows-x86_64-setup
Compression=lzma2/max
SolidCompression=yes

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "de"; MessagesFile: "compiler:Languages\German.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
Name: "it"; MessagesFile: "compiler:Languages\Italian.isl"
Name: "pl"; MessagesFile: "compiler:Languages\Polish.isl"
Name: "pt"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"
Name: "tr"; MessagesFile: "compiler:Languages\Turkish.isl"

[CustomMessages]
en.FileType=PDF document
de.FileType=PDF-Dokument
es.FileType=Documento PDF
fr.FileType=Document PDF
it.FileType=Documento PDF
pl.FileType=Dokument PDF
pt.FileType=Documento PDF
tr.FileType=PDF belgesi
en.About=View, annotate and fill in PDF documents
de.About=PDF-Dokumente ansehen, mit Anmerkungen versehen und ausfüllen
es.About=Ver, anotar y rellenar documentos PDF
fr.About=Lire, annoter et remplir des documents PDF
it.About=Leggi, annota e compila documenti PDF
pl.About=Przeglądanie i wypełnianie dokumentów PDF oraz dodawanie adnotacji
pt.About=Leia, anote e preencha documentos PDF
tr.About=PDF belgelerini görüntüleyin, doldurun ve açıklama ekleyin
en.StillOpen=Recto is still open. Please close it and try again.
de.StillOpen=Recto ist noch geöffnet. Bitte schließen und erneut versuchen.
es.StillOpen=Recto sigue abierto. Ciérrelo e inténtelo de nuevo.
fr.StillOpen=Recto est encore ouvert. Veuillez le fermer et réessayer.
it.StillOpen=Recto è ancora aperto. Chiuderlo e riprovare.
pl.StillOpen=Program Recto jest nadal otwarty. Zamknij go i spróbuj ponownie.
pt.StillOpen=O Recto ainda está aberto. Feche-o e tente novamente.
tr.StillOpen=Recto hâlâ açık. Lütfen kapatıp yeniden deneyin.
en.ForgetEverything=Also delete the settings, the list of recent documents, saved signatures and unsaved changes?
de.ForgetEverything=Auch die Einstellungen, die Liste der zuletzt geöffneten Dokumente, gespeicherte Unterschriften und nicht gespeicherte Änderungen löschen?
es.ForgetEverything=¿Eliminar también los ajustes, la lista de documentos recientes, las firmas guardadas y los cambios sin guardar?
fr.ForgetEverything=Supprimer aussi les paramètres, la liste des documents récents, les signatures enregistrées et les modifications non enregistrées ?
it.ForgetEverything=Eliminare anche le impostazioni, l’elenco dei documenti recenti, le firme salvate e le modifiche non salvate?
pl.ForgetEverything=Usunąć także ustawienia, listę ostatnich dokumentów, zapisane podpisy i niezapisane zmiany?
pt.ForgetEverything=Excluir também as configurações, a lista de documentos recentes, as assinaturas salvas e as alterações não salvas?
tr.ForgetEverything=Ayarlar, son belgeler listesi, kayıtlı imzalar ve kaydedilmemiş değişiklikler de silinsin mi?

[Tasks]
Name: "desktop"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#Files}\recto.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Files}\licences\*"; DestDir: "{app}\licences"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Recto"; Filename: "{app}\recto.exe"; Comment: "{cm:About}"
Name: "{autodesktop}\Recto"; Filename: "{app}\recto.exe"; Comment: "{cm:About}"; Tasks: desktop

[Registry]
Root: HKA; Subkey: "Software\Classes\Recto.Document"; ValueType: string; ValueName: ""; ValueData: "{cm:FileType}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Recto.Document\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\recto.exe,-2"
Root: HKA; Subkey: "Software\Classes\Recto.Document\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\recto.exe"" ""%1"""
Root: HKA; Subkey: "Software\Classes\.pdf"; Flags: uninsdeletekeyifempty
Root: HKA; Subkey: "Software\Classes\.pdf\OpenWithProgids"; ValueType: string; ValueName: "Recto.Document"; ValueData: ""; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKA; Subkey: "Software\Classes\Applications\recto.exe"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "Recto"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Applications\recto.exe\SupportedTypes"; ValueType: string; ValueName: ".pdf"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\recto.exe\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\recto.exe"" ""%1"""
Root: HKA; Subkey: "Software\Recto"; Flags: uninsdeletekeyifempty
Root: HKA; Subkey: "Software\Recto\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "Recto"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Recto\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "{cm:About}"
Root: HKA; Subkey: "Software\Recto\Capabilities"; ValueType: string; ValueName: "ApplicationIcon"; ValueData: "{app}\recto.exe,-1"
Root: HKA; Subkey: "Software\Recto\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pdf"; ValueData: "Recto.Document"
Root: HKA; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "Recto"; ValueData: "Software\Recto\Capabilities"; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\recto.exe"; ValueType: string; ValueName: ""; ValueData: "{app}\recto.exe"; Flags: uninsdeletekey

[Run]
Filename: "{app}\recto.exe"; Description: "{cm:LaunchProgram,Recto}"; Flags: nowait postinstall skipifsilent

[Code]
const
  ReadAndWrite = 2;

function IsOpen(const Path: String): Boolean;
var
  Stream: TFileStream;
begin
  Result := False;
  if not FileExists(Path) then
    Exit;
  try
    Stream := TFileStream.Create(Path, ReadAndWrite);
    Stream.Free;
  except
    Result := True;
  end;
end;

function InitializeUninstall: Boolean;
begin
  Result := True;
  while Result and IsOpen(ExpandConstant('{app}\recto.exe')) do
    Result := SuppressibleMsgBox(CustomMessage('StillOpen'), mbError, MB_RETRYCANCEL, IDCANCEL) = IDRETRY;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep <> usPostUninstall then
    Exit;
  if SuppressibleMsgBox(CustomMessage('ForgetEverything'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES then
  begin
    DelTree(ExpandConstant('{userappdata}\Recto'), True, True, True);
    DelTree(ExpandConstant('{localappdata}\Recto'), True, True, True);
  end;
end;
