; Compile par faire.py
#define App "TI-SCREEN-TURBO"
#define Exe App + ".exe"

[Setup]
; ne jamais changer : c'est ce qui relie une mise a jour a l'ancienne version
AppId={{7E0B6C52-3A41-4F0D-9C3E-5D1F2A8B4C60}
AppName={#App}
AppVersion={#Version}
AppVerName={#App}
VersionInfoVersion={#Version}
; pour l'utilisateur seul : aucune demande administrateur
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\{#App}
DisableWelcomePage=yes
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyMemo=yes
ShowLanguageDialog=no
LanguageDetectionMethod=uilanguage
; Direct3D 11.1 et l'ecran virtuel
MinVersion=10.0.17763
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupIconFile=icone.ico
UninstallDisplayIcon={app}\{#Exe}
UninstallDisplayName={#App}
WizardStyle=modern dynamic
Compression=lzma2/max
SolidCompression=yes
CloseApplications=no
OutputDir=sortie
OutputBaseFilename={#App}-Setup

[Languages]
; la premiere sert quand celle de Windows n'est pas la
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"

[Files]
Source: "{#Binaire}"; DestDir: "{app}"; DestName: "{#Exe}"; Flags: ignoreversion
Source: "..\app\fichiers\licences.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\{#App}"; Filename: "{app}\{#Exe}"

[Run]
Filename: "{app}\{#Exe}"; Description: "{cm:LaunchProgram,{#App}}"; Flags: nowait postinstall skipifsilent
; apres une mise a jour demandee dans l'app
Filename: "{app}\{#Exe}"; Flags: nowait; Check: Relance

[Registry]
; cree par l'app ("Ouvrir avec Windows"), enleve ici
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueName: "{#App}"; ValueType: none; Flags: uninsdeletevalue dontcreatekey

[UninstallDelete]
; reglages, journal et telechargements
Type: filesandordirs; Name: "{localappdata}\{#App}"

[Code]
// L'app rend l'ecran virtuel avant de partir.
procedure Fermer;
var
  Code: Integer;
begin
  if FileExists(ExpandConstant('{app}\{#Exe}')) then
    Exec(ExpandConstant('{app}\{#Exe}'), '--quitter', '', SW_HIDE, ewWaitUntilTerminated, Code);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Fermer;
end;


function Relance: Boolean;
begin
  Result := ExpandConstant('{param:RELANCE|0}') = '1';
end;

procedure CurUninstallStepChanged(Etape: TUninstallStep);
begin
  if Etape = usUninstall then Fermer;
end;
