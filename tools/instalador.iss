; Instalador do NOISQUETA (Inno Setup 6). Gerado por tools\empacotar.ps1, que
; monta antes a pasta C:\dev\pulso-dist\NOISQUETA com o exe, as DLLs, o ffmpeg
; LGPL, as licenças e o LEIA-ME. Instala só para o usuário (sem administrador).

#define AppName "NOISQUETA"
#define AppVersion GetEnv("NOISQUETA_VERSAO")
#if AppVersion == ""
  #define AppVersion "0.1.0-alpha"
#endif
#define Src "C:\dev\pulso-dist\NOISQUETA"

[Setup]
AppId={{8C7B3E2A-5D41-4F0B-9E6A-NQT000000001}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=NOISQUETA
DefaultDirName={localappdata}\Programs\NOISQUETA
DefaultGroupName=NOISQUETA
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=C:\dev\pulso-dist
OutputBaseFilename=NOISQUETA-Setup-{#AppVersion}
SetupIconFile=..\crates\pulso\assets\noisqueta.ico
UninstallDisplayIcon={app}\NOISQUETA.exe
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
LicenseFile=..\LICENSE.md
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; atualização automática: o app fecha antes; se algo ainda segurar o exe, fecha
CloseApplications=force
RestartApplications=no

[Languages]
Name: "pt"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[Tasks]
Name: "desktop"; Description: "Criar atalho na área de trabalho"; Flags: unchecked

[Files]
Source: "{#Src}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{group}\NOISQUETA"; Filename: "{app}\NOISQUETA.exe"
Name: "{group}\Leia-me"; Filename: "{app}\LEIA-ME.txt"
Name: "{group}\Desinstalar o NOISQUETA"; Filename: "{uninstallexe}"
Name: "{userdesktop}\NOISQUETA"; Filename: "{app}\NOISQUETA.exe"; Tasks: desktop

[Run]
Filename: "{app}\NOISQUETA.exe"; Description: "Abrir o NOISQUETA agora"; Flags: nowait postinstall skipifsilent
; atualização pelo botão "Reiniciar e atualizar": reabre no fim, mesmo em silêncio
Filename: "{app}\NOISQUETA.exe"; Flags: nowait; Check: Reabrir

[Code]
function Reabrir: Boolean;
begin
  Result := Pos('/REABRIR', Uppercase(GetCmdTail)) > 0;
end;
