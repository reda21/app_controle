; Script Inno Setup pour App Contrôle
; Prérequis : compiler l'application avec `cargo build --profile dist` (ou `--release`)
; puis ouvrir ce fichier avec Inno Setup Compiler (ISCC.exe installer\app_controle.iss).

#define MyAppName "App Contrôle"
#define MyAppVersion "1.0.0"
#define MyAppPublisher "App Controle Local"
#define MyAppExeName "app_controle.exe"

; Utilise le profil dist s'il existe, sinon release.
#if FileExists("..\target\dist\app_controle.exe")
  #define SourceExe "..\target\dist\app_controle.exe"
#else
  #define SourceExe "..\target\release\app_controle.exe"
#endif

[Setup]
AppId={{8F9C3A21-4B7E-4D19-9E6A-2C5F8A1D3E74}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
DefaultDirName={autopf}\AppControle
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
OutputDir=..\target\installer
OutputBaseFilename=AppControle-Setup-{#MyAppVersion}
SetupIconFile=..\assets\app_icon.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog

; Signature de code (optionnelle, pour éviter l'alerte Windows SmartScreen) :
; Configurez un outil "signtool" dans Inno Setup (Tools -> Configure Sign Tools)
; avec votre certificat Authenticode, puis décommentez les deux lignes ci-dessous :
; SignTool=signtool sign /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 $f
; SignedUninstaller=yes

[Languages]
Name: "french"; MessagesFile: "compiler:Languages\French.isl"

[Tasks]
Name: "desktopicon"; Description: "Créer un raccourci sur le Bureau"; GroupDescription: "Icônes supplémentaires :"

[Files]
Source: "{#SourceExe}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "Lancer {#MyAppName}"; Flags: nowait postinstall skipifsilent
