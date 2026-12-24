; Installateur RARAR, pour l'utilisateur seul : aucun droit d'administrateur demandé.
; Compilé par package.ps1, qui fournit Version, Arch, Source et Sortie.

[Setup]
AppId={{B5F0C6E2-6E0B-4F0B-9B7E-5D2F7C0A4E11}
AppName=RARAR
AppVersion={#Version}
AppVerName=RARAR {#Version}
AppPublisher=Rodrigue & Adel
AppCopyright=© 2026 Rodrigue & Adel
AppPublisherURL=https://github.com/realStarYAM/RARAR
AppSupportURL=https://github.com/realStarYAM/RARAR/issues
VersionInfoVersion={#Version}
VersionInfoDescription=Installateur de RARAR
PrivilegesRequired=lowest
DefaultDirName={autopf}\RARAR
DisableProgramGroupPage=yes
DisableWelcomePage=no
UninstallDisplayIcon={app}\RARAR.exe
UninstallDisplayName=RARAR
MinVersion=10.0.22000
#if Arch == "arm64"
ArchitecturesAllowed=arm64
ArchitecturesInstallIn64BitMode=arm64
#else
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
#endif
SetupIconFile=RARAR\Assets\RARAR.ico
WizardStyle=modern dynamic
Compression=lzma2/ultra64
SolidCompression=yes
; Ferme RARAR avant une mise à jour, jamais l'Explorateur, qui garde le menu chargé (voir [Code]).
CloseApplications=yes
CloseApplicationsFilter=RARAR.exe
RestartApplications=no
OutputDir={#Sortie}
OutputBaseFilename=RARAR-Windows-{#Arch}-Setup

[Languages]
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
fr.Menu=Ajouter RARAR au menu contextuel de l'Explorateur et à « Ouvrir avec »
en.Menu=Add RARAR to the Explorer context menu and to "Open with"
fr.Ouverte=RARAR est ouverte. La fermer, puis recommencer.
en.Ouverte=RARAR is running. Close it, then try again.

[Tasks]
Name: "menu"; Description: "{cm:Menu}"
Name: "bureau"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[InstallDelete]
; Une version précédente peut contenir des fichiers qui n'existent plus.
Type: filesandordirs; Name: "{app}\Views"
Type: filesandordirs; Name: "{app}\Microsoft.UI.Xaml"

[Files]
Source: "{#Source}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\RARAR"; Filename: "{app}\RARAR.exe"; Comment: "Deux amis, une compression."
Name: "{autodesktop}\RARAR"; Filename: "{app}\RARAR.exe"; Tasks: bureau

[Run]
Filename: "{app}\RARAR.exe"; Parameters: "--integrer"; Tasks: menu; Flags: runhidden
Filename: "{app}\RARAR.exe"; Parameters: "--retirer"; Tasks: not menu; Flags: runhidden
Filename: "{app}\RARAR.exe"; Description: "{cm:LaunchProgram,RARAR}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{app}\RARAR.exe"; Parameters: "--retirer"; RunOnceId: "Menu"; Flags: runhidden

[Code]
{ L'Explorateur garde rarar_shell.dll chargée. Windows permet de la renommer, pas de l'effacer : elle
  part dans le dossier temporaire, et la nouvelle prend sa place sans redémarrer l'Explorateur. }
procedure EcarterMenu;
var
  Dll, Ancienne: String;
begin
  Dll := ExpandConstant('{app}\rarar_shell.dll');
  if not FileExists(Dll) or DeleteFile(Dll) then Exit;
  Ancienne := GenerateUniqueName(ExpandConstant('{%TEMP}'), '.ancien');
  if not RenameFile(Dll, Ancienne) then
    RenameFile(Dll, GenerateUniqueName(ExpandConstant('{app}'), '.ancien'));
end;

procedure CurStepChanged(Etape: TSetupStep);
begin
  if Etape = ssInstall then EcarterMenu;
end;

function InitializeUninstall: Boolean;
begin
  { Même nom que dans Support/SingleInstance.cs. }
  Result := True;
  while Result and CheckForMutexes('RARAR-Ouverte') do
    Result := SuppressibleMsgBox(CustomMessage('Ouverte'), mbError, MB_RETRYCANCEL, IDCANCEL) = IDRETRY;
end;

procedure CurUninstallStepChanged(Etape: TUninstallStep);
begin
  if Etape = usUninstall then EcarterMenu;
  if Etape = usPostUninstall then DelTree(ExpandConstant('{app}\*.ancien'), False, True, False);
end;
