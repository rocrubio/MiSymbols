; MiSymbols setup. Build it with tools\build.ps1.
;
; Setup copies the files and owns the Start menu shortcut and the "Installed
; apps" entry. The logon task, closing and starting the app and removing what
; it wrote are the app's own tested steps (src\install), called through hidden
; arguments.
;
; ISCC /DPreview makes a harmless build that only shows one page and quits, for
; looking at the pages: no administrator rights, nothing installed, run or
; written. Run it with /VIEW=main|progress|done|error|still|ask|removed and
; /LANG=english|spanish|catalan.
#define Exe "..\target\release\misymbols.exe"
#define Version GetVersionNumbersString(Exe)
; "1.0.0.0" without its last part.
#define ShortVersion RemoveFileExt(Version)

[Setup]
AppId={{E066BCA8-8A72-41CA-85BB-CD4DBD345BC2}
AppName=MiSymbols
AppVersion={#Version}
AppVerName=MiSymbols
AppPublisher=rocrubio
AppPublisherURL=https://github.com/rocrubio/MiSymbols
AppSupportURL=https://github.com/rocrubio/MiSymbols/issues
VersionInfoVersion={#Version}
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
DisableProgramGroupPage=yes
DisableDirPage=yes
; One page of our own (see "Pages" in [Code]) on a dark ground.
WizardStyle=modern dark hidebevels
WizardBackColor=#121214
WizardSizePercent=100
DisableWelcomePage=yes
DisableReadyPage=yes
ShowLanguageDialog=no
UsePreviousLanguage=no
UsePreviousTasks=no
; A folder given once with /DIR is not remembered (see PrepareToInstall).
UsePreviousAppDir=no
SetupIconFile=..\assets\app.ico
Compression=lzma2
SolidCompression=yes
CloseApplications=no
OutputDir=..\dist
#ifdef Preview
PrivilegesRequired=lowest
Uninstallable=no
CreateAppDir=no
OutputBaseFilename=MiSymbols-Setup-Preview
#else
; Program Files and a scheduled task with the highest privileges.
PrivilegesRequired=admin
DefaultDirName={autopf}\MiSymbols
UninstallDisplayIcon={app}\misymbols.exe
UninstallDisplayName=MiSymbols
OutputBaseFilename=MiSymbols-Setup
#endif

; Picked from Windows' display language; the first one is the fallback.
[Languages]
Name: english; MessagesFile: "compiler:Default.isl"
Name: spanish; MessagesFile: "compiler:Languages\Spanish.isl"
Name: catalan; MessagesFile: "compiler:Languages\Catalan.isl"

[CustomMessages]
english.Tagline=Symbols and emoji, one keystroke away.
english.Version=Version %1
english.StartUp=Start with Windows
english.Install=Install
english.Update=Update
english.Cancel=Cancel
english.Close=Close
english.TryAgain=Try again
english.Installing=Installing MiSymbols
english.Updating=Updating MiSymbols
english.Copying=Copying files…
english.Closing=Closing MiSymbols…
english.Ready=MiSymbols is ready
english.ReadyNote=Press Win+. in any app.
english.Open=Open MiSymbols
english.Failed=MiSymbols could not be installed
english.StillOpen=MiSymbols is still open
english.CloseIt=Quit it from its icon next to the clock. Then try again.
english.OtherAccount=Administrator permission was given with a different account. Sign in with an administrator account and run this again from there.
english.UnknownAccount=Could not check which account is signed in to the desktop, so nothing was changed. Make sure the desktop and taskbar are running, then try again.
english.NotSetUp=The files were copied, but MiSymbols could not be set up to run. Run this setup again.
english.AskUninstall=Uninstall MiSymbols?
english.Uninstall=Uninstall
english.DeleteData=Also delete my MiSymbols data
english.DataNote=Your chosen skin tones and settings. Deleting them cannot be undone.
english.Removing=Removing MiSymbols…
english.Removed=MiSymbols was removed
english.Kept=Your MiSymbols data was kept.
english.Deleted=Your MiSymbols data was deleted.
english.NotDeleted=Some of your MiSymbols data could not be deleted. It is in %1.
english.NotRemoved=The sign-in task could not be removed. You can delete "MiSymbols" in Task Scheduler.
english.CannotRemove=MiSymbols cannot be uninstalled from this account
english.WrongFolder=MiSymbols can only be installed in %1, so nothing was changed.
spanish.Tagline=Símbolos y emojis a una tecla de distancia.
spanish.Version=Versión %1
spanish.StartUp=Iniciar con Windows
spanish.Install=Instalar
spanish.Update=Actualizar
spanish.Cancel=Cancelar
spanish.Close=Cerrar
spanish.TryAgain=Reintentar
spanish.Installing=Instalando MiSymbols
spanish.Updating=Actualizando MiSymbols
spanish.Copying=Copiando archivos…
spanish.Closing=Cerrando MiSymbols…
spanish.Ready=MiSymbols está listo
spanish.ReadyNote=Pulsa Win+. en cualquier aplicación.
spanish.Open=Abrir MiSymbols
spanish.Failed=No se ha podido instalar MiSymbols
spanish.StillOpen=MiSymbols sigue abierto
spanish.CloseIt=Ciérralo desde su icono junto al reloj. Después, vuelve a intentarlo.
spanish.OtherAccount=El permiso de administrador se ha dado con otra cuenta. Inicia sesión con una cuenta de administrador y vuelve a ejecutar esto desde allí.
spanish.UnknownAccount=No se ha podido comprobar qué cuenta ha iniciado sesión en el escritorio, así que no se ha cambiado nada. Comprueba que el escritorio y la barra de tareas estén en marcha y vuelve a intentarlo.
spanish.NotSetUp=Se han copiado los archivos, pero no se ha podido preparar MiSymbols para funcionar. Vuelve a ejecutar este instalador.
spanish.AskUninstall=¿Desinstalar MiSymbols?
spanish.Uninstall=Desinstalar
spanish.DeleteData=Eliminar también mis datos de MiSymbols
spanish.DataNote=Los tonos de piel elegidos y los ajustes. La eliminación no se puede deshacer.
spanish.Removing=Quitando MiSymbols…
spanish.Removed=Se ha quitado MiSymbols
spanish.Kept=Se han conservado tus datos de MiSymbols.
spanish.Deleted=Se han eliminado tus datos de MiSymbols.
spanish.NotDeleted=No se han podido eliminar algunos de tus datos de MiSymbols. Están en %1.
spanish.NotRemoved=No se ha podido quitar la tarea de inicio. Puedes eliminar «MiSymbols» en el Programador de tareas.
spanish.CannotRemove=MiSymbols no se puede desinstalar desde esta cuenta
spanish.WrongFolder=MiSymbols solo se puede instalar en %1, así que no se ha cambiado nada.
catalan.Tagline=Símbols i emojis a una tecla de distància.
catalan.Version=Versió %1
catalan.StartUp=Inicia amb el Windows
catalan.Install=Instal·la
catalan.Update=Actualitza
catalan.Cancel=Cancel·la
catalan.Close=Tanca
catalan.TryAgain=Torna-ho a provar
catalan.Installing=S'està instal·lant MiSymbols
catalan.Updating=S'està actualitzant MiSymbols
catalan.Copying=S'estan copiant els fitxers…
catalan.Closing=S'està tancant MiSymbols…
catalan.Ready=MiSymbols està a punt
catalan.ReadyNote=Prem Win+. en qualsevol aplicació.
catalan.Open=Obre MiSymbols
catalan.Failed=No s'ha pogut instal·lar MiSymbols
catalan.StillOpen=MiSymbols encara és obert
catalan.CloseIt=Surt-ne des de la seva icona al costat del rellotge. Després, torna-ho a provar.
catalan.OtherAccount=El permís d'administrador s'ha donat amb un altre compte. Inicia la sessió amb un compte d'administrador i torna a executar això des d'allà.
catalan.UnknownAccount=No s'ha pogut comprovar quin compte té la sessió iniciada a l'escriptori, així que no s'ha canviat res. Comprova que l'escriptori i la barra de tasques funcionin i torna-ho a provar.
catalan.NotSetUp=S'han copiat els fitxers, però no s'ha pogut preparar MiSymbols per funcionar. Torna a executar aquest instal·lador.
catalan.AskUninstall=Vols desinstal·lar MiSymbols?
catalan.Uninstall=Desinstal·la
catalan.DeleteData=Elimina també les meves dades de MiSymbols
catalan.DataNote=Els tons de pell triats i la configuració. L'eliminació no es pot desfer.
catalan.Removing=S'està eliminant MiSymbols…
catalan.Removed=S'ha eliminat MiSymbols
catalan.Kept=S'han conservat les teves dades de MiSymbols.
catalan.Deleted=S'han eliminat les teves dades de MiSymbols.
catalan.NotDeleted=No s'han pogut eliminar algunes de les teves dades de MiSymbols. Són a %1.
catalan.NotRemoved=No s'ha pogut eliminar la tasca d'inici. Pots eliminar «MiSymbols» al Programador de tasques.
catalan.CannotRemove=MiSymbols no es pot desinstal·lar des d'aquest compte
catalan.WrongFolder=MiSymbols només es pot instal·lar a %1, així que no s'ha canviat res.

[Files]
; The logo on the setup page.
Source: "..\assets\app.ico"; Flags: dontcopy
#ifndef Preview
; First, so that the check before anything is installed can unpack it quickly.
Source: "{#Exe}"; DestDir: "{app}"; DestName: "misymbols.exe"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\RUST-LIBRARY-NOTICES.html"; DestDir: "{app}"; Flags: ignoreversion

[Tasks]
Name: startup; Description: "{cm:StartUp}"

[Icons]
Name: "{autoprograms}\MiSymbols"; Filename: "{app}\misymbols.exe"

[UninstallDelete]
Type: dirifempty; Name: "{app}"

[Run]
; As the signed-in user: it only asks the elevated instance to open its panel.
Filename: "{app}\misymbols.exe"; Description: "{cm:LaunchProgram,MiSymbols}"; Flags: nowait postinstall skipifsilent runasoriginaluser
#endif

[Code]
// Pages
//
// Setup and Uninstall show one column of their own, "the stage", over Inno's
// window: logo, a few lines, a switch, a bar and two buttons. The controls are
// native ones (keyboard and screen readers work), painted here.
// Sizes are those of a 96 dpi screen, through ScaleX and ScaleY.
const
  StageW = 440;
  StageH = 490;
  // Colours are $BBGGRR.
  White = $E8E7E7;
  Dim = $969494;
  Amber = $3DBDFF;
  Accent = $FF840A;
  // What a control is painted as.
  kStage = 0;
  kText = 1;
  kPrimary = 2;
  kQuiet = 3;
  kSwitch = 4;
  kBar = 5;
  // The window itself: not painted, only watched for its close button.
  kForm = 6;
  // What the stage shows.
  vMain = 0;
  vProgress = 1;
  vDone = 2;
  vError = 3;
  vStill = 4;

type
  TPaintMsg = record
    Wnd, Msg: Longword;
    WParam, LParam: Longint;
    Time: Longword;
    X, Y, Extra: Longint;
  end;

function SetWindowSubclass(Wnd, Proc, Id, Data: Longword): BOOL; external 'SetWindowSubclass@comctl32.dll stdcall';
function RemoveWindowSubclass(Wnd, Proc, Id: Longword): BOOL; external 'RemoveWindowSubclass@comctl32.dll stdcall';
function DefSubclassProc(Wnd, Msg: Longword; WParam, LParam: Longint): Longint; external 'DefSubclassProc@comctl32.dll stdcall';
function GetDC(Wnd: Longword): Longword; external 'GetDC@user32.dll stdcall';
function ReleaseDC(Wnd, DC: Longword): Integer; external 'ReleaseDC@user32.dll stdcall';
function ValidateRect(Wnd, Rect: Longword): BOOL; external 'ValidateRect@user32.dll stdcall';
function InvalidateRect(Wnd, Rect: Longword; Erase: BOOL): BOOL; external 'InvalidateRect@user32.dll stdcall';
function RedrawWindow(Wnd, Rect, Region, Flags: Longword): BOOL; external 'RedrawWindow@user32.dll stdcall';
function UpdateWindow(Wnd: Longword): BOOL; external 'UpdateWindow@user32.dll stdcall';
function GetClientRect(Wnd: Longword; var R: TRect): BOOL; external 'GetClientRect@user32.dll stdcall';
function GetWindowRect(Wnd: Longword; var R: TRect): BOOL; external 'GetWindowRect@user32.dll stdcall';
function IsWindowEnabled(Wnd: Longword): BOOL; external 'IsWindowEnabled@user32.dll stdcall';
function GetFocus: Longword; external 'GetFocus@user32.dll stdcall';
function GetWindowText(Wnd: Longword; Text: String; Max: Integer): Integer; external 'GetWindowTextW@user32.dll stdcall';
function DrawText(DC: Longword; Text: String; Len: Integer; var R: TRect; Format: Longword): Integer; external 'DrawTextW@user32.dll stdcall';
function FillRect(DC: Longword; var R: TRect; Brush: Longword): Integer; external 'FillRect@user32.dll stdcall';
function CreateSolidBrush(Color: Longint): Longword; external 'CreateSolidBrush@gdi32.dll stdcall';
function CreateCompatibleDC(DC: Longword): Longword; external 'CreateCompatibleDC@gdi32.dll stdcall';
function CreateCompatibleBitmap(DC: Longword; W, H: Integer): Longword; external 'CreateCompatibleBitmap@gdi32.dll stdcall';
function SelectObject(DC, Obj: Longword): Longword; external 'SelectObject@gdi32.dll stdcall';
function DeleteObject(Obj: Longword): BOOL; external 'DeleteObject@gdi32.dll stdcall';
function DeleteDC(DC: Longword): BOOL; external 'DeleteDC@gdi32.dll stdcall';
function GetStockObject(Index: Integer): Longword; external 'GetStockObject@gdi32.dll stdcall';
function RoundRect(DC: Longword; L, T, R, B, W, H: Integer): BOOL; external 'RoundRect@gdi32.dll stdcall';
function SetStretchBltMode(DC: Longword; Mode: Integer): Integer; external 'SetStretchBltMode@gdi32.dll stdcall';
function StretchBlt(DC: Longword; X, Y, W, H: Integer; Src: Longword; SX, SY, SW, SH: Integer; Rop: Longword): BOOL; external 'StretchBlt@gdi32.dll stdcall';
function SetBkMode(DC: Longword; Mode: Integer): Integer; external 'SetBkMode@gdi32.dll stdcall';
function SetTextColor(DC: Longword; Color: Longint): Longint; external 'SetTextColor@gdi32.dll stdcall';
function PrivateExtractIcons(FileName: String; Index, CX, CY: Integer; var Icon, Id: Longword; Count, Flags: Longword): Longword; external 'PrivateExtractIconsW@user32.dll stdcall';
function DrawIconEx(DC: Longword; X, Y: Integer; Icon: Longword; W, H: Integer; Step, Brush, Flags: Longword): BOOL; external 'DrawIconEx@user32.dll stdcall';
function BitBlt(DC: Longword; X, Y, W, H: Integer; Src: Longword; SX, SY: Integer; Rop: Longword): BOOL; external 'BitBlt@gdi32.dll stdcall';
function GetTickCount: Longword; external 'GetTickCount@kernel32.dll stdcall';
function SetTimer(Wnd, Id, Ms, Proc: Longword): Longword; external 'SetTimer@user32.dll stdcall';
function KillTimer(Wnd, Id: Longword): BOOL; external 'KillTimer@user32.dll stdcall';
function SetForegroundWindow(Wnd: Longword): BOOL; external 'SetForegroundWindow@user32.dll stdcall';
function AllowSetForegroundWindow(Pid: Longword): BOOL; external 'AllowSetForegroundWindow@user32.dll stdcall';
function PeekMessage(var Msg: TPaintMsg; Wnd, Min, Max, Remove: Longword): BOOL; external 'PeekMessageW@user32.dll stdcall';
function TranslateMessage(var Msg: TPaintMsg): BOOL; external 'TranslateMessage@user32.dll stdcall';
function DispatchMessage(var Msg: TPaintMsg): Longint; external 'DispatchMessageW@user32.dll stdcall';

var
  Host: TSetupForm;
  Stage: TPanel;
  Glyph, Title, Sub, Body, Note: TNewStaticText;
  Toggle: TNewCheckBox;
  Bar: TNewProgressBar;
  Primary, Secondary: TNewButton;
  View: Integer;
  Logo, Hot, PaintProc: Longword;
  Painted: array of Longword;
  Confirmed, Dismissed: Boolean;
  // The switch's knob, from 0 (off) to 1000 (on): where its glide started, where
  // it is going (-1 before it was first painted) and when it set off.
  KnobFrom, KnobTo: Integer;
  KnobStart: Longword;

// The stage's ground, from rgb(28,28,32) at the top to rgb(18,18,20).
function Ground(Y: Integer): Longint;
var
  H, C: Integer;
begin
  H := ScaleY(StageH);
  C := 28 - 10 * Y div H;
  Result := C + C * 256 + (32 - 12 * Y div H) * 65536;
end;

procedure Fill(DC: Longword; L, T, W, H: Integer; Color: Longint);
var
  R: TRect;
  Brush: Longword;
begin
  R.Left := L;
  R.Top := T;
  R.Right := L + W;
  R.Bottom := T + H;
  Brush := CreateSolidBrush(Color);
  FillRect(DC, R, Brush);
  DeleteObject(Brush);
end;

// One rounded rectangle of Pill, inset by Inset on every side.
procedure RoundFill(DC: Longword; W, H, Radius, Inset: Integer; Color: Longint);
var
  Brush, Old: Longword;
begin
  Brush := CreateSolidBrush(Color);
  Old := SelectObject(DC, Brush);
  RoundRect(DC, Inset, Inset, W + 1 - Inset, H + 1 - Inset, (Radius - Inset) * 2, (Radius - Inset) * 2);
  SelectObject(DC, Old);
  DeleteObject(Brush);
end;

// A rounded rectangle with a two pixel rim (none if Rim = Color), drawn four
// times as large and scaled down to smooth it.
procedure Pill(DC: Longword; L, T, W, H, Radius: Integer; Color, Rim, Behind: Longint);
var
  Mem, Bmp, OldBmp, OldPen: Longword;
begin
  Mem := CreateCompatibleDC(DC);
  Bmp := CreateCompatibleBitmap(DC, W * 4, H * 4);
  OldBmp := SelectObject(Mem, Bmp);
  OldPen := SelectObject(Mem, GetStockObject(8));
  // -1: over what is already there, so that its corners leave it alone.
  if Behind = -1 then
    StretchBlt(Mem, 0, 0, W * 4, H * 4, DC, L, T, W, H, $CC0020)
  else
    Fill(Mem, 0, 0, W * 4, H * 4, Behind);
  RoundFill(Mem, W * 4, H * 4, Radius * 4, 0, Rim);
  if Rim <> Color then
    RoundFill(Mem, W * 4, H * 4, Radius * 4, 8, Color);
  SetStretchBltMode(DC, 4);
  StretchBlt(DC, L, T, W, H, Mem, 0, 0, W * 4, H * 4, $CC0020);
  SelectObject(Mem, OldPen);
  SelectObject(Mem, OldBmp);
  DeleteObject(Bmp);
  DeleteDC(Mem);
end;

// The app's icon, from 256 pixels down, over the stage's ground.
procedure DrawLogo(DC: Longword);
var
  Mem, Bmp, Old: Longword;
  Size, Top, Row: Integer;
begin
  Size := ScaleX(88);
  Top := ScaleY(40);
  Mem := CreateCompatibleDC(DC);
  Bmp := CreateCompatibleBitmap(DC, 256, 256);
  Old := SelectObject(Mem, Bmp);
  for Row := 0 to 255 do
    Fill(Mem, 0, Row, 256, 1, Ground(Top + Row * Size div 256));
  DrawIconEx(Mem, 0, 0, Logo, 256, 256, 0, 0, 3);
  SetStretchBltMode(DC, 4);
  StretchBlt(DC, (ScaleX(StageW) - Size) div 2, Top, Size, Size, Mem, 0, 0, 256, 256, $CC0020);
  SelectObject(Mem, Old);
  DeleteObject(Bmp);
  DeleteDC(Mem);
end;

// Colour B over colour A, Part thousandths of the way.
function Blend(A, B: Longint; Part: Integer): Longint;
var
  I, Low, High, Shift: Integer;
begin
  Result := 0;
  Shift := 1;
  for I := 0 to 2 do
  begin
    Low := (A div Shift) mod 256;
    High := (B div Shift) mod 256;
    Result := Result + (Low + (High - Low) * Part div 1000) * Shift;
    Shift := Shift * 256;
  end;
end;

// Where the knob is now: fast off the mark and settling gently.
function KnobNow: Integer;
var
  Elapsed: Longword;
  Left: Integer;
begin
  Result := KnobTo;
  Elapsed := GetTickCount - KnobStart;
  if (KnobFrom <> KnobTo) and (Elapsed < 200) then
  begin
    Left := 1000 - Integer(Elapsed) * 5;
    Result := KnobTo - (KnobTo - KnobFrom) * (Left * Left div 1000 * Left div 1000) div 1000;
  end;
end;

// Follows the switch's state, from wherever the knob is: a second click turns it
// round on the way. The timer paints it until it has arrived.
function Knob(Wnd: Longword): Integer;
var
  Want: Integer;
begin
  if SendMessage(Wnd, $F0, 0, 0) = 1 then
    Want := 1000
  else
    Want := 0;
  if KnobTo < 0 then
  begin
    KnobFrom := Want;
    KnobTo := Want;
  end else if Want <> KnobTo then
  begin
    KnobFrom := KnobNow;
    KnobTo := Want;
    KnobStart := GetTickCount;
    SetTimer(Wnd, 1, 10, 0);
  end;
  Result := KnobNow;
end;

// Painted off screen and copied in one go, so that nothing flickers.
procedure Paint(Wnd: Longword; Kind: Integer; Color: Longint);
var
  Screen, Buffer, OldBuffer, DC, OldFont: Longword;
  Part: Integer;
  R, Own, Back: TRect;
  W, H, Y, Row, Len, Max, Radius, X, Inset: Integer;
  Face, Behind: Longint;
  Text: String;
  Focused: Boolean;
begin
  GetClientRect(Wnd, R);
  W := R.Right;
  H := R.Bottom;
  GetWindowRect(Wnd, Own);
  GetWindowRect(Stage.Handle, Back);
  Y := Own.Top - Back.Top;
  Screen := GetDC(Wnd);
  DC := CreateCompatibleDC(Screen);
  Buffer := CreateCompatibleBitmap(Screen, W, H);
  OldBuffer := SelectObject(DC, Buffer);
  for Row := 0 to H - 1 do
    Fill(DC, 0, Row, W, 1, Ground(Y + Row));
  Behind := Ground(Y + H div 2);
  // A ring only once the keyboard is used (UISF_HIDEFOCUS).
  Focused := (GetFocus = Wnd) and (SendMessage(Wnd, $129, 0, 0) and 1 = 0);
  SetLength(Text, 1024);
  SetLength(Text, GetWindowText(Wnd, Text, 1024));
  OldFont := SelectObject(DC, SendMessage(Wnd, $31, 0, 0));
  SetBkMode(DC, 1);
  SetTextColor(DC, Color);

  case Kind of
    kStage:
      if not Glyph.Visible then
        DrawLogo(DC);
    kText:
      // Centred, wrapped.
      DrawText(DC, Text, Length(Text), R, $811);
    kPrimary, kQuiet:
      begin
        Radius := ScaleX(9);
        if Kind = kPrimary then
        begin
          Face := Accent;
          if Hot = Wnd then Face := $FF962E;
        end else
        begin
          Face := $2E2B2B;
          if Hot = Wnd then Face := $3B3838;
        end;
        if Focused then
          Pill(DC, 0, 0, W, H, Radius, Face, White, Behind)
        else
          Pill(DC, 0, 0, W, H, Radius, Face, Face, Behind);
        if IsWindowEnabled(Wnd) then
          SetTextColor(DC, $FFFFFF)
        else
          SetTextColor(DC, Dim);
        DrawText(DC, Text, Length(Text), R, $825);
      end;
    kSwitch:
      begin
        X := W - ScaleX(42);
        Row := (H - ScaleY(22)) div 2;
        Part := Knob(Wnd);
        Face := Blend($444040, Accent, Part);
        if Focused then
          Pill(DC, X, Row, ScaleX(42), ScaleY(22), ScaleY(11), Face, White, Behind)
        else
          Pill(DC, X, Row, ScaleX(42), ScaleY(22), ScaleY(11), Face, Face, Behind);
        Inset := ScaleY(3);
        Len := ScaleY(22) - 2 * Inset;
        X := X + Inset + (ScaleX(42) - 2 * Inset - Len) * Part div 1000;
        Pill(DC, X, Row + Inset, Len, Len, Len div 2, $FFFFFF, $FFFFFF, -1);
        R.Right := W - ScaleX(50);
        // Left, centred upright.
        DrawText(DC, Text, Length(Text), R, $824);
      end;
    kBar:
      begin
        Pill(DC, 0, 0, W, H, H div 2, $3A3636, $3A3636, Behind);
        Max := SendMessage(Wnd, $407, 0, 0);
        if Max > 0 then
        begin
          Len := MulDiv(W, SendMessage(Wnd, $408, 0, 0), Max);
          if Len >= H then
            Pill(DC, 0, 0, Len, H, H div 2, Accent, Accent, Behind);
        end;
      end;
  end;
  SelectObject(DC, OldFont);
  // SRCCOPY.
  BitBlt(Screen, 0, 0, W, H, DC, 0, 0, $CC0020);
  SelectObject(DC, OldBuffer);
  DeleteObject(Buffer);
  DeleteDC(DC);
  ReleaseDC(Wnd, Screen);
end;

function PaintedProc(Wnd, Msg: Longword; WParam, LParam: Longint; Id, Data: Longword): Longint;
begin
  if Data = kForm then
  begin
    // WM_CLOSE: the close button or Alt+F4, also while a click is still waiting.
    if Msg = $10 then
      Dismissed := True;
    Result := DefSubclassProc(Wnd, Msg, WParam, LParam);
  end else if Msg = $14 then
    Result := 1
  else if (Msg = $113) and (WParam = 1) and (Data and $FF = kSwitch) then
  begin
    // The knob's glide. The timer ends with it, painted or not.
    if KnobNow = KnobTo then
      KillTimer(Wnd, 1);
    InvalidateRect(Wnd, 0, False);
    Result := 0;
  end
  else if Msg = $F then
  begin
    Paint(Wnd, Data and $FF, Data shr 8);
    ValidateRect(Wnd, 0);
    Result := 0;
  end else
  begin
    // CM_MOUSEENTER and CM_MOUSELEAVE.
    if Msg = $B013 then Hot := Wnd;
    if Msg = $B014 then Hot := 0;
    Result := DefSubclassProc(Wnd, Msg, WParam, LParam);
    // Whatever changes how a control looks.
    case Msg of
      $7, $8, $A, $C, $F1, $F3, $F4, $100, $101, $128, $201, $202, $203, $402, $B013, $B014:
        InvalidateRect(Wnd, 0, False);
    end;
  end;
end;

procedure Own(Control: TWinControl; Kind: Integer; Color: Longint);
var
  Count: Integer;
begin
  Count := GetArrayLength(Painted);
  SetArrayLength(Painted, Count + 1);
  Painted[Count] := Control.Handle;
  SetWindowSubclass(Control.Handle, PaintProc, 1, Kind + Color * 256);
end;

// The painting must end before the script does: a window destroyed later would
// call into nothing and crash.
procedure Unpaint;
var
  I: Integer;
begin
  for I := 0 to GetArrayLength(Painted) - 1 do
    RemoveWindowSubclass(Painted[I], PaintProc, 1);
  SetArrayLength(Painted, 0);
end;

procedure Place(Control: TControl; Left, Top, Width, Height: Integer);
begin
  Control.SetBounds(ScaleX(Left), ScaleY(Top), ScaleX(Width), ScaleY(Height));
end;

function NewText(Top, Height, Size: Integer; Color: Longint): TNewStaticText;
begin
  Result := TNewStaticText.Create(Host);
  Result.AutoSize := False;
  Result.ShowAccelChar := False;
  Result.Parent := Stage;
  Result.Font.Name := 'Segoe UI';
  Result.Font.Size := Size;
  Place(Result, 30, Top, StageW - 60, Height);
  Own(Result, kText, Color);
end;

function NewButton(Top, Height, Kind: Integer): TNewButton;
begin
  Result := TNewButton.Create(Host);
  Result.Parent := Stage;
  Result.Font.Name := 'Segoe UI Semibold';
  Result.Font.Size := 10;
  Place(Result, 80, Top, StageW - 160, Height);
  Own(Result, Kind, White);
end;

// Builds the stage over Form. AppIcon is a file with the app's icon in it.
procedure BuildStage(Form: TSetupForm; AppIcon: String; Progress: TNewProgressBar);
var
  Id: Longword;
begin
  Host := Form;
  KnobTo := -1;
  PaintProc := CreateCallback(@PaintedProc);
  // Without a file, the logo loaded before stays.
  if AppIcon <> '' then
    PrivateExtractIcons(AppIcon, 0, 256, 256, Logo, Id, 1, 0);
  Stage := TPanel.Create(Host);
  Stage.Parent := Host;
  Stage.BevelOuter := bvNone;
  Stage.SetBounds(0, 0, ScaleX(StageW), ScaleY(StageH));

  Glyph := NewText(60, 60, 34, Amber);
  Glyph.Font.Name := 'Segoe MDL2 Assets';
  Glyph.Caption := #$E7BA;
  Glyph.Visible := False;
  Title := NewText(142, 62, 17, White);
  Title.Font.Name := 'Segoe UI Semibold';
  Sub := NewText(206, 40, 9, Dim);
  Body := NewText(244, 66, 10, White);
  Note := NewText(352, 36, 9, Dim);

  Toggle := TNewCheckBox.Create(Host);
  // Hidden before it has a window: hiding it afterwards, before the form is
  // shown, does not take.
  Toggle.Visible := False;
  Toggle.Parent := Stage;
  Toggle.Font.Name := 'Segoe UI';
  Toggle.Font.Size := 10;
  Place(Toggle, 50, 312, StageW - 100, 30);
  Own(Toggle, kSwitch, White);

  Bar := Progress;
  if Bar <> nil then
  begin
    Bar.Parent := Stage;
    Place(Bar, 70, 290, StageW - 140, 6);
    Own(Bar, kBar, 0);
  end;

  Primary := NewButton(394, 40, kPrimary);
  Secondary := NewButton(442, 34, kQuiet);
  Own(Stage, kStage, 0);
  Stage.BringToFront;
end;

procedure SetText(Control: TNewStaticText; Text: String);
begin
  if Control.Caption <> Text then
    Control.Caption := Text;
  Control.Visible := Text <> '';
end;

// Shows one view. An empty text hides its control.
procedure ShowView(NewView: Integer; ATitle, ASub, ABody, ANote, APrimary, ASecondary: String);
begin
  View := NewView;
  Place(Title, 30, 142, StageW - 60, 62);
  Place(Sub, 30, 206, StageW - 60, 36);
  Place(Body, 30, 244, StageW - 60, 66);
  Place(Note, 30, 352, StageW - 60, 36);
  Glyph.Visible := View = vError;
  SetText(Title, ATitle);
  SetText(Sub, ASub);
  SetText(Body, ABody);
  SetText(Note, ANote);
  Toggle.Visible := False;
  if Bar <> nil then
    Bar.Visible := View = vProgress;
  Primary.Caption := APrimary;
  Primary.Visible := APrimary <> '';
  Primary.Default := Primary.Visible;
  Secondary.Caption := ASecondary;
  Secondary.Enabled := True;
  Secondary.Visible := ASecondary <> '';
  Secondary.Cancel := Secondary.Visible;
  // Escape closes a page that has one button only.
  Primary.Cancel := not Secondary.Visible;
  // RDW_INVALIDATE and RDW_ALLCHILDREN.
  RedrawWindow(Stage.Handle, 0, 0, $81);
  // Fails while the window is not up yet, which does no harm.
  try
    if Primary.Visible then
      Host.ActiveControl := Primary
    else if Secondary.Visible then
      Host.ActiveControl := Secondary;
  except
    Log('No focus yet');
  end;
end;

procedure ShowMainPage(Action: String);
begin
  ShowView(vMain, 'MiSymbols', FmtMessage(CustomMessage('Version'), ['{#ShortVersion}']),
    CustomMessage('Tagline'), '', Action, CustomMessage('Cancel'));
  Place(Title, 30, 142, StageW - 60, 40);
  Place(Sub, 30, 184, StageW - 60, 30);
  Place(Body, 30, 228, StageW - 60, 66);
  Toggle.Caption := CustomMessage('StartUp');
  Toggle.Visible := True;
end;

procedure ShowFailure(Heading, Text, Action: String);
begin
  ShowView(vError, Heading, '', Text, '', Action, CustomMessage('Close'));
  Place(Body, 30, 214, StageW - 60, 130);
end;

procedure ShowStillOpen(Action, Other: String);
begin
  ShowView(vStill, CustomMessage('StillOpen'), '', CustomMessage('CloseIt'), '', Action, Other);
  Place(Body, 30, 216, StageW - 60, 66);
end;

procedure ShowAsk;
begin
  ShowView(vMain, CustomMessage('AskUninstall'), '', '', CustomMessage('DataNote'),
    CustomMessage('Uninstall'), CustomMessage('Cancel'));
  Toggle.Caption := CustomMessage('DeleteData');
  Toggle.Visible := True;
  Place(Toggle, 50, 234, StageW - 100, 30);
  Place(Note, 40, 278, StageW - 80, 80);
end;

function NewForm: TSetupForm;
begin
  Result := CreateCustomForm(ScaleX(StageW), ScaleY(StageH), True, True);
  Result.Caption := 'MiSymbols';
  // CreateCustomForm enlarges the sizes it is given once more.
  Result.ClientWidth := ScaleX(StageW);
  Result.ClientHeight := ScaleY(StageH);
  Result.Position := poScreenCenter;
end;

#ifdef Preview
// Preview build: show one page, then quit. Nothing else happens.

procedure PreviewClose(Sender: TObject);
begin
  Host.Close;
end;

function InitializeSetup: Boolean;
var
  Form: TSetupForm;
  Page: String;
  Progress: TNewProgressBar;
begin
  Result := False;
  Page := Lowercase(ExpandConstant('{param:VIEW|main}'));
  ExtractTemporaryFile('app.ico');
  Form := NewForm;
  try
    Progress := TNewProgressBar.Create(Form);
    Progress.Parent := Form;
    BuildStage(Form, ExpandConstant('{tmp}\app.ico'), Progress);
    Primary.OnClick := @PreviewClose;
    Secondary.OnClick := @PreviewClose;
    if Page = 'progress' then
    begin
      ShowView(vProgress, CustomMessage('Installing'), CustomMessage('Copying'), '', '', '', CustomMessage('Cancel'));
      Bar.Position := 60;
    end else if Page = 'done' then
      ShowView(vDone, CustomMessage('Ready'), '', CustomMessage('ReadyNote'), '', CustomMessage('Open'), CustomMessage('Close'))
    else if Page = 'error' then
      ShowFailure(CustomMessage('Failed'), CustomMessage('UnknownAccount'), CustomMessage('TryAgain'))
    else if Page = 'still' then
      ShowStillOpen(CustomMessage('TryAgain'), CustomMessage('Close'))
    else if Page = 'ask' then
      ShowAsk
    else if Page = 'removed' then
      ShowView(vDone, CustomMessage('Removed'), '', CustomMessage('Kept'), '', CustomMessage('Close'), '')
    else
    begin
      ShowMainPage(CustomMessage('Install'));
      Toggle.Checked := True;
    end;
    Form.ShowModal;
  finally
    Unpaint;
    Stage := nil;
    Form.Free;
  end;
end;

#else

// What --setup-check answers (src\install).
const
  CheckNew = 0;
  CheckStarts = 10;
  CheckDoesNotStart = 11;
  CheckOtherAccount = 2;
  // What the version 0 installer wrote for "Installed apps".
  OldEntry = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\MiSymbols';

var
  CheckCode: Integer;
  Stopped, Installed, SetUp, ToggleSet: Boolean;
  Problem: Integer;
  HelperDir: String;

// Runs a step of the app and waits; -1 if it could not be started.
function RunStep(Exe, Params: String): Integer;
var
  Code: Integer;
begin
  if Exec(Exe, Params, '', SW_HIDE, ewWaitUntilTerminated, Code) then
    Result := Code
  else
    Result := -1;
  Log(Format('%s %s: %d', [Exe, Params, Result]));
end;

function Running: Boolean;
begin
  Result := CheckForMutexes('Local\MiSymbols.Instance');
end;

// The message for an account that may not install, or ''.
function AccountProblem(Code: Integer): String;
begin
  if (Code = CheckNew) or (Code = CheckStarts) or (Code = CheckDoesNotStart) then
    Result := ''
  else if Code = CheckOtherAccount then
    Result := CustomMessage('OtherAccount')
  else
    Result := CustomMessage('UnknownAccount');
end;

// Setup

// The app as run before it is installed: a copy in a folder that only
// administrators can write. {tmp} may be open to the user's unelevated
// programs, which could swap the file between one run and the next.
function Helper: String;
begin
  Result := AddBackslash(HelperDir) + 'misymbols.exe';
end;

// The copy is kept only if it is the one this setup was built with, checked
// where nobody else can change it any more. Without it every step fails.
procedure MakeHelper;
begin
  HelperDir := ExpandConstant('{commonpf}\MiSymbols-setup-') + IntToStr(Random(1000000000));
  ExtractTemporaryFile('misymbols.exe');
  if not (ForceDirectories(HelperDir)
    and CopyFile(ExpandConstant('{tmp}\misymbols.exe'), Helper, False)
    and (CompareText(GetSHA256OfFile(Helper), '{#GetSHA256OfFile(Exe)}') = 0)) then
    DeleteFile(Helper);
end;

// Whether the command line itself says if MiSymbols starts with Windows.
function StartupGiven: Boolean;
begin
  Result := (Pos('/TASKS=', Uppercase(GetCmdTail)) > 0)
    or (Pos('startup', Lowercase(ExpandConstant('{param:MERGETASKS|}'))) > 0);
end;

function AlreadyInstalled: Boolean;
begin
  Result := FileExists(AddBackslash(WizardDirValue) + 'misymbols.exe');
end;

procedure PrimaryClick(Sender: TObject);
begin
  if View = vMain then
  begin
    WizardForm.TasksList.Checked[0] := Toggle.Checked;
    WizardForm.NextButton.OnClick(WizardForm.NextButton);
  end else if View = vDone then
    WizardForm.NextButton.OnClick(WizardForm.NextButton)
  else
  begin
    // Back to the first page and on again.
    WizardForm.BackButton.OnClick(WizardForm.BackButton);
    WizardForm.NextButton.OnClick(WizardForm.NextButton);
  end;
end;

procedure SecondaryClick(Sender: TObject);
begin
  if (View = vDone) or (Installed and (View = vError)) then
  begin
    // Without opening MiSymbols.
    if WizardForm.RunList.Items.Count > 0 then
      WizardForm.RunList.Checked[0] := False;
    WizardForm.NextButton.OnClick(WizardForm.NextButton);
  end else
    WizardForm.Close;
end;

procedure CancelButtonClick(CurPageID: Integer; var Cancel, Confirm: Boolean);
begin
  Confirm := False;
end;

// Inno's buttons stay, out of sight: ours click them.
procedure Banish(Button: TNewButton);
begin
  Button.Left := -ScaleX(2000);
  Button.TabStop := False;
  Button.Default := False;
  Button.Cancel := False;
end;

procedure InitializeWizard;
begin
  WizardForm.Caption := 'MiSymbols';
  WizardForm.ClientWidth := ScaleX(StageW);
  WizardForm.ClientHeight := ScaleY(StageH);
  WizardForm.Position := poScreenCenter;
  WizardForm.OuterNotebook.Visible := False;
  WizardForm.Bevel.Visible := False;

  ExtractTemporaryFile('app.ico');
  // Asked before anything is changed.
  MakeHelper;
  CheckCode := RunStep(Helper, '--setup-check');

  BuildStage(WizardForm, ExpandConstant('{tmp}\app.ico'), WizardForm.ProgressGauge);
  Primary.OnClick := @PrimaryClick;
  Secondary.OnClick := @SecondaryClick;
end;

procedure CurPageChanged(CurPageID: Integer);
var
  Action: String;
begin
  Banish(WizardForm.BackButton);
  Banish(WizardForm.NextButton);
  Banish(WizardForm.CancelButton);
  if CurPageID = wpSelectTasks then
  begin
    if AlreadyInstalled then
      Action := CustomMessage('Update')
    else
      Action := CustomMessage('Install');
    if AccountProblem(CheckCode) <> '' then
      ShowFailure(CustomMessage('Failed'), AccountProblem(CheckCode), '')
    else
    begin
      // An update keeps what was chosen; a new installation starts with Windows.
      if not ToggleSet and not StartupGiven then
        WizardForm.TasksList.Checked[0] := CheckCode <> CheckDoesNotStart;
      ToggleSet := True;
      ShowMainPage(Action);
      Toggle.Checked := WizardForm.TasksList.Checked[0];
    end;
  end else if CurPageID = wpInstalling then
  begin
    if AlreadyInstalled then
      Action := CustomMessage('Updating')
    else
      Action := CustomMessage('Installing');
    ShowView(vProgress, Action, CustomMessage('Copying'), '', '', '', '');
  end else if CurPageID = wpFinished then
  begin
    if SetUp then
      ShowView(vDone, CustomMessage('Ready'), '', CustomMessage('ReadyNote'), '', CustomMessage('Open'), CustomMessage('Close'))
    else
    begin
      ShowFailure(CustomMessage('Failed'), CustomMessage('NotSetUp'), '');
      if WizardForm.RunList.Items.Count > 0 then
        WizardForm.RunList.Checked[0] := False;
    end;
  end;
  Stage.BringToFront;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Folder: String;
begin
  Result := AccountProblem(CheckCode);
  // The app runs elevated, so it may not come from a folder anyone can write,
  // as /DIR could name.
  Folder := ExpandConstant('{autopf}\MiSymbols');
  if (Result = '') and (CompareText(RemoveBackslash(WizardDirValue), Folder) <> 0) then
    Result := FmtMessage(CustomMessage('WrongFolder'), [Folder]);
  if Result <> '' then
  begin
    ShowFailure(CustomMessage('Failed'), Result, '');
    Exit;
  end;
  if Running then
  begin
    ShowView(vProgress, CustomMessage('Updating'), CustomMessage('Closing'), '', '', '', '');
    UpdateWindow(Stage.Handle);
    Stopped := True;
    // It waits for the process to end.
    if (RunStep(Helper, '--setup-stop') <> 0) or Running then
    begin
      Result := CustomMessage('StillOpen') + #13#10 + CustomMessage('CloseIt');
      ShowStillOpen(CustomMessage('TryAgain'), CustomMessage('Close'));
    end;
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Choice: String;
begin
  if CurStep = ssPostInstall then
  begin
    Installed := True;
    // Setup has its own entry by now; two would show in "Installed apps".
    RegDeleteKeyIncludingSubkeys(HKLM64, OldEntry);
    // A silent update keeps what was chosen, unless the command line says.
    if WizardSilent and not StartupGiven and (CheckCode = CheckDoesNotStart) then
      Choice := 'off'
    else if WizardIsTaskSelected('startup') then
      Choice := 'on'
    else
      Choice := 'off';
    SetUp := RunStep(ExpandConstant('{app}\misymbols.exe'), '--setup-finish ' + Choice) = 0;
  end;
end;

procedure DeinitializeSetup;
begin
  Unpaint;
  // Setup gave up after closing the app: the old one starts again.
  if Stopped and not SetUp then
    RunStep(Helper, '--setup-run');
  if HelperDir <> '' then
    DelTree(HelperDir, True, True, True);
end;

// Uninstall

// What our own page chose, 'keep' or 'delete'; '' for anyone else's run, and
// always with /VERYSILENT, which never deletes data.
function Chosen: String;
begin
  if Pos('/VERYSILENT', Uppercase(GetCmdTail)) > 0 then
    Result := ''
  else
    Result := Lowercase(ExpandConstant('{param:VIEWERUI|}'));
end;

// Not {app}: nothing runs elevated from any other folder.
function AppExe: String;
begin
  Result := ExpandConstant('{autopf}\MiSymbols\misymbols.exe');
end;

// A file with the app's icon: the uninstaller's own if the app is gone.
function IconFile: String;
begin
  if FileExists(AppExe) then
    Result := AppExe
  else
    Result := ExpandConstant('{uninstallexe}');
end;

// Why this account may not uninstall, or ''. Without the app there is nothing
// to ask, and refusing would leave no way to remove the rest.
function UninstallProblem: String;
begin
  if FileExists(AppExe) then
    Result := AccountProblem(RunStep(AppExe, '--setup-check'))
  else
    Result := '';
end;

// What --setup-remove would have done, for when the app is gone. 0 when nothing
// of it is left.
function RemoveWithoutApp: Integer;
var
  Tasks: String;
begin
  Tasks := ExpandConstant('{sys}\schtasks.exe');
  Result := 0;
  if RunStep(Tasks, '/Query /TN MiSymbols') = 0 then
    Result := RunStep(Tasks, '/Delete /TN MiSymbols /F');
  RegDeleteKeyIncludingSubkeys(HKLM64, OldEntry);
end;

// Closes the app; true when nothing of it runs any more.
function CloseApp: Boolean;
begin
  Result := not Running;
  if not Result then
    Result := (RunStep(AppExe, '--setup-stop') = 0) and not Running;
end;

procedure AskPrimaryClick(Sender: TObject);
begin
  Primary.Enabled := False;
  Confirmed := CloseApp;
  // Closed while waiting: nothing is removed.
  if Dismissed then
    Confirmed := False
  else if Confirmed then
    Host.Close
  else
  begin
    ShowStillOpen(CustomMessage('TryAgain'), CustomMessage('Cancel'));
    Toggle.Visible := True;
    Place(Toggle, 50, 292, StageW - 100, 30);
  end;
  Primary.Enabled := True;
end;

procedure AskSecondaryClick(Sender: TObject);
begin
  Host.Close;
end;

// Windows Settings starts unins000.exe plainly. Our page asks, then starts it
// again silently, so no stock question or message appears; /VIEWERUI marks that
// second run.
function InitializeUninstall: Boolean;
var
  Form: TSetupForm;
  Params, Why: String;
  Code: Integer;
begin
  Result := True;
  Why := UninstallProblem;
  if UninstallSilent then
  begin
    // Not from another account, whose sign-in task would stay, and never
    // around a running app: then nothing is removed.
    Result := (Why = '') and CloseApp;
    Exit;
  end;
  Form := NewForm;
  try
    BuildStage(Form, IconFile, nil);
    Primary.OnClick := @AskPrimaryClick;
    Secondary.OnClick := @AskSecondaryClick;
    Own(Form, kForm, 0);
    if Why <> '' then
    begin
      Primary.OnClick := @AskSecondaryClick;
      ShowView(vError, CustomMessage('CannotRemove'), '', Why, '', CustomMessage('Close'), '');
      Place(Body, 30, 214, StageW - 60, 130);
    end else
      ShowAsk;
    Form.ActiveControl := Primary;
    Result := False;
    Form.ShowModal;
    if Confirmed then
    begin
      Params := '/SILENT /SUPPRESSMSGBOXES /NORESTART /VIEWERUI=';
      if Toggle.Checked then
        Params := Params + 'delete'
      else
        Params := Params + 'keep';
      AllowSetForegroundWindow($FFFFFFFF);
      // If it cannot start again, Inno's own way still works.
      Result := not Exec(ExpandConstant('{uninstallexe}'), Params, '', SW_SHOWNORMAL, ewNoWait, Code);
    end;
  finally
    Unpaint;
    Stage := nil;
    Form.Free;
  end;
end;

// The window of the silent run; /VERYSILENT never shows it.
procedure InitializeUninstallProgressForm;
begin
  UninstallProgressForm.Caption := 'MiSymbols';
  UninstallProgressForm.ClientWidth := ScaleX(StageW);
  UninstallProgressForm.ClientHeight := ScaleY(StageH);
  UninstallProgressForm.Position := poScreenCenter;
  UninstallProgressForm.OuterNotebook.Visible := False;
  UninstallProgressForm.CancelButton.Visible := False;
  BuildStage(UninstallProgressForm, IconFile, UninstallProgressForm.ProgressBar);
  ShowView(vProgress, CustomMessage('Removing'), '', '', '', '', '');
end;

procedure ShowRemoved(Deleted: Boolean);
var
  Form: TSetupForm;
  Data, Left: String;
begin
  if not Deleted then
    Data := CustomMessage('Kept')
  else if DirExists(ExpandConstant('{localappdata}\MiSymbols')) then
    Data := FmtMessage(CustomMessage('NotDeleted'), ['%LOCALAPPDATA%\MiSymbols'])
  else
    Data := CustomMessage('Deleted');
  Left := '';
  if Problem <> 0 then
    Left := CustomMessage('NotRemoved');
  // The progress window is gone by now, and its controls with it.
  Unpaint;
  Form := NewForm;
  try
    // misymbols.exe is gone by now: the logo is the one loaded before.
    BuildStage(Form, '', nil);
    Primary.OnClick := @AskSecondaryClick;
    ShowView(vDone, CustomMessage('Removed'), '', Data, Left, CustomMessage('Close'), '');
    Place(Note, 30, 320, StageW - 60, 60);
    Form.ActiveControl := Primary;
    Form.ShowModal;
  finally
    Unpaint;
    Stage := nil;
    Form.Free;
  end;
end;

procedure DeinitializeUninstall;
begin
  Unpaint;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Params: String;
begin
  // While misymbols.exe is still there.
  if CurUninstallStep = usUninstall then
  begin
    Params := '--setup-remove';
    if Chosen = 'delete' then
      Params := Params + ' --delete-data';
    if FileExists(AppExe) then
      Problem := RunStep(AppExe, Params)
    else
      Problem := RemoveWithoutApp;
  end else if (CurUninstallStep = usDone) and (Chosen <> '') then
    ShowRemoved(Chosen = 'delete');
end;

#endif
