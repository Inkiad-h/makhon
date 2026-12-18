; The installer's window, laid out like the Windows 11 App Installer: one page that asks, shows
; progress, and then starts Makhon. Included by makhon.iss.
;
; Inno Setup still does all the work. Its own wizard pages sit hidden behind one panel (Page)
; and the buttons here press the wizard's buttons. The buttons and check boxes are real Windows
; controls, so the keyboard and screen readers work; only their painting is replaced (Subclass),
; with GDI+ for smooth edges. In a high-contrast theme they keep the look Windows gives them.

[Code]
type
  TStage = (stAsk, stBusy, stDone, stFailed);
  TPaintRect = record
    Left, Top, Right, Bottom: Integer;
  end;
  TGdiplusInput = record
    Version, DebugCallback, NoThread, NoCodecs: Longword;
  end;
  TThemeOptions = record
    Flags, Mask: Longword;
  end;
  TTrackMouse = record
    Size, Flags, Window, HoverTime: Longword;
  end;

const
  REPO_URL = 'https://github.com/Inkiad-h/makhon';
  PRIVACY_URL = 'https://github.com/Inkiad-h/makhon#privacy';

  // What a subclassed control is painted as.
  KIND_BUTTON = 1;
  KIND_CHECK = 2;
  KIND_PROGRESS = 3;
  // Room around a button for its focus ring.
  RING = 3;

  WM_SETFOCUS = $0007;
  WM_KILLFOCUS = $0008;
  WM_ENABLE = $000A;
  WM_SETTEXT = $000C;
  WM_PAINT = $000F;
  WM_ERASEBKGND = $0014;
  WM_GETFONT = $0031;
  WM_NCDESTROY = $0082;
  BM_GETCHECK = $00F0;
  BM_SETCHECK = $00F1;
  BM_GETSTATE = $00F2;
  BM_SETSTATE = $00F3;
  BM_SETSTYLE = $00F4;
  WM_UPDATEUISTATE = $0128;
  WM_QUERYUISTATE = $0129;
  WM_MOUSEMOVE = $0200;
  WM_LBUTTONDOWN = $0201;
  WM_LBUTTONUP = $0202;
  WM_CAPTURECHANGED = $0215;
  WM_MOUSELEAVE = $02A3;

var
  Page: TPanel;
  Title, PublisherLabel, VersionLabel, NeedsLabel, NeedsList, StatusLabel: TNewStaticText;
  ErrorLabel, NoteIcon, NoteLabel: TNewStaticText;
  AboutLink, NoteLink: TNewStaticText;
  DesktopCheck, LaunchCheck: TNewCheckBox;
  MainButton, OtherButton: TNewButton;
  Progress: TPanel;
  Stage: TStage;
  OldVersion, Problem: String;
  LaunchAfter: Boolean;
  // Colours, as Windows has them ($BBGGRR).
  Back, Ink, SoftInk, Accent, OnAccent, Edge, Track: TColor;
  Hot: Longword;         // the control under the mouse
  Done, Total: Integer;  // progress
  Painting: Longword;    // the subclass callback
  Gdiplus: Longword;

function GetDC(Wnd: Longword): Longword; external 'GetDC@user32.dll stdcall setuponly';
function ReleaseDC(Wnd, DC: Longword): Integer; external 'ReleaseDC@user32.dll stdcall setuponly';
function GetClientRect(Wnd: Longword; var R: TPaintRect): Boolean; external 'GetClientRect@user32.dll stdcall setuponly';
function ValidateRect(Wnd, R: Longword): Boolean; external 'ValidateRect@user32.dll stdcall setuponly';
function IsWindowEnabled(Wnd: Longword): Boolean; external 'IsWindowEnabled@user32.dll stdcall setuponly';
function GetFocus: Longword; external 'GetFocus@user32.dll stdcall setuponly';
function TrackMouseEvent(var T: TTrackMouse): Boolean; external 'TrackMouseEvent@user32.dll stdcall setuponly';
function GetWindowTextW(Wnd: Longword; Text: String; Max: Integer): Integer; external 'GetWindowTextW@user32.dll stdcall setuponly';
function DrawTextW(DC: Longword; Text: String; Len: Integer; var R: TPaintRect; Flags: Longword): Integer; external 'DrawTextW@user32.dll stdcall setuponly';
function CreateCompatibleDC(DC: Longword): Longword; external 'CreateCompatibleDC@gdi32.dll stdcall setuponly';
function CreateCompatibleBitmap(DC: Longword; W, H: Integer): Longword; external 'CreateCompatibleBitmap@gdi32.dll stdcall setuponly';
function SelectObject(DC, Obj: Longword): Longword; external 'SelectObject@gdi32.dll stdcall setuponly';
function DeleteObject(Obj: Longword): Boolean; external 'DeleteObject@gdi32.dll stdcall setuponly';
function DeleteDC(DC: Longword): Boolean; external 'DeleteDC@gdi32.dll stdcall setuponly';
function SetTextColor(DC, Color: Longword): Longword; external 'SetTextColor@gdi32.dll stdcall setuponly';
function SetBkMode(DC: Longword; Mode: Integer): Integer; external 'SetBkMode@gdi32.dll stdcall setuponly';
function BitBlt(DC: Longword; X, Y, W, H: Integer; Src: Longword; SX, SY: Integer; Rop: Longword): Boolean; external 'BitBlt@gdi32.dll stdcall setuponly';
function SetWindowSubclass(Wnd, Proc, Id, Data: Longword): Boolean; external 'SetWindowSubclass@comctl32.dll stdcall setuponly';
function RemoveWindowSubclass(Wnd, Proc, Id: Longword): Boolean; external 'RemoveWindowSubclass@comctl32.dll stdcall setuponly';
function DefSubclassProc(Wnd, Msg, W, L: Longword): Longword; external 'DefSubclassProc@comctl32.dll stdcall setuponly';
function SetWindowThemeAttribute(Wnd, Kind: Longword; var Options: TThemeOptions; Size: Longword): Longword; external 'SetWindowThemeAttribute@uxtheme.dll stdcall setuponly delayload';
function DwmSetWindowAttribute(Wnd, Attribute: Longword; var Value: Longword; Size: Longword): Longword; external 'DwmSetWindowAttribute@dwmapi.dll stdcall setuponly delayload';

function GdiplusStartup(var Token: Longword; var Input: TGdiplusInput; Output: Longword): Longword; external 'GdiplusStartup@gdiplus.dll stdcall setuponly';
procedure GdiplusShutdown(Token: Longword); external 'GdiplusShutdown@gdiplus.dll stdcall setuponly';
function GdipCreateFromHDC(DC: Longword; var G: Longword): Longword; external 'GdipCreateFromHDC@gdiplus.dll stdcall setuponly';
function GdipDeleteGraphics(G: Longword): Longword; external 'GdipDeleteGraphics@gdiplus.dll stdcall setuponly';
function GdipSetSmoothingMode(G, Mode: Longword): Longword; external 'GdipSetSmoothingMode@gdiplus.dll stdcall setuponly';
function GdipSetPixelOffsetMode(G, Mode: Longword): Longword; external 'GdipSetPixelOffsetMode@gdiplus.dll stdcall setuponly';
function GdipCreateSolidFill(Color: Longword; var B: Longword): Longword; external 'GdipCreateSolidFill@gdiplus.dll stdcall setuponly';
function GdipDeleteBrush(B: Longword): Longword; external 'GdipDeleteBrush@gdiplus.dll stdcall setuponly';
function GdipCreatePen1(Color: Longword; Width: Single; PenUnit: Integer; var P: Longword): Longword; external 'GdipCreatePen1@gdiplus.dll stdcall setuponly';
function GdipSetPenLineCap197819(P, StartCap, EndCap, DashCap: Longword): Longword; external 'GdipSetPenLineCap197819@gdiplus.dll stdcall setuponly';
function GdipDeletePen(P: Longword): Longword; external 'GdipDeletePen@gdiplus.dll stdcall setuponly';
function GdipCreatePath(Mode: Longword; var Path: Longword): Longword; external 'GdipCreatePath@gdiplus.dll stdcall setuponly';
function GdipDeletePath(Path: Longword): Longword; external 'GdipDeletePath@gdiplus.dll stdcall setuponly';
function GdipAddPathArc(Path: Longword; X, Y, W, H, Start, Sweep: Single): Longword; external 'GdipAddPathArc@gdiplus.dll stdcall setuponly';
function GdipAddPathLine(Path: Longword; X1, Y1, X2, Y2: Single): Longword; external 'GdipAddPathLine@gdiplus.dll stdcall setuponly';
function GdipClosePathFigure(Path: Longword): Longword; external 'GdipClosePathFigure@gdiplus.dll stdcall setuponly';
function GdipFillPath(G, B, Path: Longword): Longword; external 'GdipFillPath@gdiplus.dll stdcall setuponly';
function GdipDrawPath(G, P, Path: Longword): Longword; external 'GdipDrawPath@gdiplus.dll stdcall setuponly';
function GdipGraphicsClear(G, Color: Longword): Longword; external 'GdipGraphicsClear@gdiplus.dll stdcall setuponly';

// ---- Colours ----

function Rgb(R, G, B: Integer): TColor;
begin
  Result := R or (G shl 8) or (B shl 16);
end;

// Part of A over B, 0 to 100.
function Mix(A, B: TColor; Part: Integer): TColor;
begin
  Result := Rgb(
    ((A and $FF) * Part + (B and $FF) * (100 - Part)) div 100,
    (((A shr 8) and $FF) * Part + ((B shr 8) and $FF) * (100 - Part)) div 100,
    (((A shr 16) and $FF) * Part + ((B shr 16) and $FF) * (100 - Part)) div 100);
end;

// GDI+ wants $AARRGGBB.
function Argb(C: TColor): Longword;
begin
  Result := $FF000000 or ((C and $FF) shl 16) or (C and $FF00) or ((C shr 16) and $FF);
end;

// The Windows accent colour, in the shade Windows 11 apps use on this background.
function AccentShade: TColor;
var
  Shades: AnsiString;
  I: Integer;
begin
  if IsDarkInstallMode then Result := Rgb($60, $CD, $FF) else Result := Rgb($00, $5F, $B8);
  if RegQueryBinaryValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Explorer\Accent', 'AccentPalette', Shades) then
    if Length(Shades) >= 28 then
    begin
      // Seven RGBA colours from lightest to darkest: the second, or the fifth.
      if IsDarkInstallMode then I := 5 else I := 17;
      Result := Rgb(Ord(Shades[I]), Ord(Shades[I + 1]), Ord(Shades[I + 2]));
    end;
end;

procedure PickColours;
begin
  if HighContrastActive then
  begin
    Back := clBtnFace; Ink := clBtnText; SoftInk := clBtnText; Accent := clHotLight;
  end else if IsDarkInstallMode then
  begin
    Back := Rgb($20, $20, $20); Ink := Rgb($FF, $FF, $FF); SoftInk := Rgb($C5, $C5, $C5);
    Edge := Rgb($9A, $9A, $9A); Track := Rgb($9A, $9A, $9A);
    OnAccent := Rgb(0, 0, 0); Accent := AccentShade;
  end else
  begin
    Back := Rgb($F3, $F3, $F3); Ink := Rgb($1B, $1B, $1B); SoftInk := Rgb($5F, $5F, $5F);
    Edge := Rgb($86, $86, $86); Track := Rgb($86, $86, $86);
    OnAccent := Rgb($FF, $FF, $FF); Accent := AccentShade;
  end;
end;

// ---- Painting ----

function RoundPath(X, Y, W, H, Radius: Single): Longword;
var
  D: Single;
begin
  D := Radius * 2;
  GdipCreatePath(0, Result);
  GdipAddPathArc(Result, X, Y, D, D, 180, 90);
  GdipAddPathArc(Result, X + W - D, Y, D, D, 270, 90);
  GdipAddPathArc(Result, X + W - D, Y + H - D, D, D, 0, 90);
  GdipAddPathArc(Result, X, Y + H - D, D, D, 90, 90);
  GdipClosePathFigure(Result);
end;

procedure FillRound(G: Longword; X, Y, W, H, Radius: Single; Color: TColor);
var
  Path, Brush: Longword;
begin
  Path := RoundPath(X, Y, W, H, Radius);
  GdipCreateSolidFill(Argb(Color), Brush);
  GdipFillPath(G, Brush, Path);
  GdipDeleteBrush(Brush);
  GdipDeletePath(Path);
end;

// A line Width thick, just inside the rectangle.
procedure DrawRound(G: Longword; X, Y, W, H, Radius, Width: Single; Color: TColor);
var
  Path, Pen: Longword;
begin
  Path := RoundPath(X + Width / 2, Y + Width / 2, W - Width, H - Width, Radius);
  GdipCreatePen1(Argb(Color), Width, 2, Pen);
  GdipDrawPath(G, Pen, Path);
  GdipDeletePen(Pen);
  GdipDeletePath(Path);
end;

procedure DrawTick(G: Longword; X, Y, Size: Single; Color: TColor);
var
  Path, Pen: Longword;
begin
  GdipCreatePath(0, Path);
  GdipAddPathLine(Path, X + Size * 0.27, Y + Size * 0.52, X + Size * 0.43, Y + Size * 0.68);
  GdipAddPathLine(Path, X + Size * 0.43, Y + Size * 0.68, X + Size * 0.74, Y + Size * 0.35);
  GdipCreatePen1(Argb(Color), Size * 0.07, 2, Pen);
  GdipSetPenLineCap197819(Pen, 2, 2, 0);
  GdipDrawPath(G, Pen, Path);
  GdipDeletePen(Pen);
  GdipDeletePath(Path);
end;

function ControlText(Wnd: Longword): String;
begin
  SetLength(Result, 200);
  SetLength(Result, GetWindowTextW(Wnd, Result, 200));
end;

procedure PaintControl(Wnd, Kind: Longword);
var
  Screen, DC, Bitmap, OldBitmap, OldFont, G: Longword;
  R: TPaintRect;
  Fill, TextColor: TColor;
  Gap, W, H, Box, Line: Single;
  Pressed, Focused: Boolean;
begin
  GetClientRect(Wnd, R);
  if (R.Right <= 0) or (R.Bottom <= 0) then Exit;
  Screen := GetDC(Wnd);
  DC := CreateCompatibleDC(Screen);
  Bitmap := CreateCompatibleBitmap(Screen, R.Right, R.Bottom);
  OldBitmap := SelectObject(DC, Bitmap);
  OldFont := SelectObject(DC, SendMessage(Wnd, WM_GETFONT, 0, 0));
  SetBkMode(DC, 1);

  GdipCreateFromHDC(DC, G);
  GdipSetSmoothingMode(G, 4);
  GdipSetPixelOffsetMode(G, 4);
  GdipGraphicsClear(G, Argb(Back));

  Line := ScaleX(1);
  W := R.Right;
  H := R.Bottom;
  // The ring only shows once the keyboard is used, like everywhere in Windows.
  Focused := (GetFocus = Wnd) and ((SendMessage(Wnd, WM_QUERYUISTATE, 0, 0) and 1) = 0);
  Pressed := (Kind <> KIND_PROGRESS) and ((SendMessage(Wnd, BM_GETSTATE, 0, 0) and 4) <> 0);
  TextColor := Ink;

  if Kind = KIND_BUTTON then
  begin
    Gap := ScaleX(RING);
    if not IsWindowEnabled(Wnd) then
    begin
      Fill := Mix(Ink, Back, 22);
      TextColor := Back;
    end else if Pressed then
    begin
      Fill := Mix(Accent, Back, 80);
      TextColor := Mix(OnAccent, Fill, 75);
    end else
    begin
      if Hot = Wnd then Fill := Mix(Accent, Back, 90) else Fill := Accent;
      TextColor := OnAccent;
    end;
    if Focused then DrawRound(G, 0, 0, W, H, ScaleX(6), ScaleX(2), Ink);
    FillRound(G, Gap, Gap, W - 2 * Gap, H - 2 * Gap, ScaleX(4), Fill);
    if IsWindowEnabled(Wnd) and not Pressed then
    begin
      // The slightly darker lower edge that makes it look raised.
      FillRound(G, Gap, Gap, W - 2 * Gap, H - 2 * Gap, ScaleX(4), Mix(Rgb(0, 0, 0), Fill, 30));
      FillRound(G, Gap, Gap, W - 2 * Gap, H - 2 * Gap - Line, ScaleX(4), Fill);
    end;
  end;

  if Kind = KIND_CHECK then
  begin
    Gap := ScaleX(RING);
    Box := ScaleX(20);
    if Focused then DrawRound(G, 0, 0, W, H, ScaleX(6), ScaleX(2), Ink);
    if SendMessage(Wnd, BM_GETCHECK, 0, 0) = 1 then
    begin
      Fill := Accent;
      if Pressed then Fill := Mix(Accent, Back, 80) else if Hot = Wnd then Fill := Mix(Accent, Back, 90);
      FillRound(G, Gap, (H - Box) / 2, Box, Box, ScaleX(4), Fill);
      DrawTick(G, Gap, (H - Box) / 2, Box, OnAccent);
    end else
    begin
      Fill := Mix(Rgb(255, 255, 255), Back, 60);
      if IsDarkInstallMode then Fill := Mix(Rgb(0, 0, 0), Back, 15);
      if Pressed then Fill := Mix(Ink, Back, 12) else if Hot = Wnd then Fill := Mix(Ink, Back, 5);
      FillRound(G, Gap, (H - Box) / 2, Box, Box, ScaleX(4), Fill);
      DrawRound(G, Gap, (H - Box) / 2, Box, Box, ScaleX(4), Line, Edge);
    end;
  end;

  if Kind = KIND_PROGRESS then
  begin
    Box := ScaleY(3);
    FillRound(G, 0, (H - Line) / 2, W, Line, Line / 2, Track);
    if (Total > 0) and (Done > 0) then
    begin
      W := MulDiv(R.Right, Done, Total);  // "/" on two integers drops the fraction here
      if W < Box then W := Box;
      FillRound(G, 0, (H - Box) / 2, W, Box, Box / 2, Accent);
    end;
  end;
  GdipDeleteGraphics(G);

  if Kind <> KIND_PROGRESS then
  begin
    SetTextColor(DC, TextColor);
    if Kind = KIND_BUTTON then
      DrawTextW(DC, ControlText(Wnd), -1, R, $25)      // centred on one line
    else begin
      R.Left := ScaleX(RING + 20 + 8);
      DrawTextW(DC, ControlText(Wnd), -1, R, $24);     // left, centred vertically
    end;
  end;

  BitBlt(Screen, 0, 0, R.Right, R.Bottom, DC, 0, 0, $00CC0020);
  SelectObject(DC, OldFont);
  SelectObject(DC, OldBitmap);
  DeleteObject(Bitmap);
  DeleteDC(DC);
  ReleaseDC(Wnd, Screen);
end;

function Subclass(Wnd, Msg, W, L, Id, Kind: Longword): Longword;
var
  T: TTrackMouse;
begin
  Result := 0;
  case Msg of
    WM_PAINT:
      begin
        PaintControl(Wnd, Kind);
        ValidateRect(Wnd, 0);
        Exit;
      end;
    WM_ERASEBKGND:
      begin
        Result := 1;
        Exit;
      end;
    BM_SETSTYLE:
      // Only changes how Windows would draw it.
      if Kind = KIND_BUTTON then Exit;
    WM_NCDESTROY:
      RemoveWindowSubclass(Wnd, Painting, Id);
  end;

  Result := DefSubclassProc(Wnd, Msg, W, L);

  case Msg of
    WM_MOUSEMOVE:
      if Hot <> Wnd then
      begin
        Hot := Wnd;
        T.Size := 16;
        T.Flags := 2;
        T.Window := Wnd;
        TrackMouseEvent(T);
        PaintControl(Wnd, Kind);
      end;
    WM_MOUSELEAVE:
      begin
        if Hot = Wnd then Hot := 0;
        PaintControl(Wnd, Kind);
      end;
    // Windows paints buttons right away for these, so paint over it right away.
    WM_SETFOCUS, WM_KILLFOCUS, WM_ENABLE, WM_SETTEXT, BM_SETSTATE, BM_SETCHECK, WM_UPDATEUISTATE,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_CAPTURECHANGED:
      PaintControl(Wnd, Kind);
  end;
end;

procedure PaintOurselves(Control: TWinControl; Kind: Longword);
begin
  if not HighContrastActive then
    SetWindowSubclass(Control.Handle, Painting, 1, Kind);
end;

// ---- Building the window ----

function AddText(Left, Top, Width, Size: Integer; Text: String; Color: TColor): TNewStaticText;
begin
  Result := TNewStaticText.Create(WizardForm);
  Result.Parent := Page;
  Result.AutoSize := False;
  Result.WordWrap := True;
  Result.ShowAccelChar := False;
  Result.StyleElements := [];
  Result.Color := Back;
  Result.Font.Name := 'Segoe UI';
  Result.Font.Height := -ScaleY(Size);
  Result.Font.Color := Color;
  Result.SetBounds(ScaleX(Left), ScaleY(Top), ScaleX(Width), ScaleY(Size));
  Result.Caption := Text;
  Result.AdjustHeight;
end;

procedure LinkClick(Sender: TObject);
var
  Url: String;
  Code: Integer;
begin
  if Sender = NoteLink then Url := PRIVACY_URL else Url := REPO_URL;
  ShellExecAsOriginalUser('open', Url, '', '', SW_SHOWNORMAL, ewNoWait, Code);
end;

function AddLink(Left, Top: Integer; Text: String): TNewStaticText;
begin
  Result := AddText(Left, Top, 300, 14, Text, Accent);
  Result.WordWrap := False;
  Result.AutoSize := True;
  Result.Cursor := crHandPoint;
  Result.OnClick := @LinkClick;
end;

function AddButton(Left: Integer): TNewButton;
begin
  Result := TNewButton.Create(WizardForm);
  Result.Parent := Page;
  Result.Font.Name := 'Segoe UI';
  Result.Font.Height := -ScaleY(14);
  Result.SetBounds(ScaleX(Left - RING), ScaleY(260 - RING), ScaleX(120 + 2 * RING), ScaleY(32 + 2 * RING));
end;

function AddCheck(Top: Integer; Text: String): TNewCheckBox;
begin
  Result := TNewCheckBox.Create(WizardForm);
  Result.Parent := Page;
  Result.Font.Name := 'Segoe UI';
  Result.Font.Height := -ScaleY(14);
  Result.Color := Back;
  Result.SetBounds(ScaleX(25 - RING), ScaleY(Top), ScaleX(220), ScaleY(26));
  Result.Caption := Text;
end;

function OlderThanInstalled: Boolean;
var
  Ours, Theirs: Int64;
begin
  Result := StrToVersion('{#AppVersion}', Ours) and StrToVersion(OldVersion, Theirs)
    and (ComparePackedVersion(Ours, Theirs) < 0);
end;

procedure SetStage(NewStage: TStage);
var
  Verb: String;
begin
  Stage := NewStage;
  DesktopCheck.Visible := Stage = stAsk;
  LaunchCheck.Visible := Stage = stAsk;
  StatusLabel.Visible := Stage = stBusy;
  Progress.Visible := Stage = stBusy;
  ErrorLabel.Visible := Stage = stFailed;
  NeedsLabel.Visible := Stage <> stFailed;
  NeedsList.Visible := Stage <> stFailed;
  MainButton.Visible := Stage <> stBusy;
  OtherButton.Visible := True;
  OtherButton.Enabled := True;

  if OldVersion = '' then Verb := 'Install'
  else if CompareStr(OldVersion, '{#AppVersion}') = 0 then Verb := 'Reinstall'
  else if OlderThanInstalled then Verb := 'Downgrade'
  else Verb := 'Update';

  case Stage of
    stAsk:
      begin
        Title.Caption := Verb + ' Makhon?';
        MainButton.Caption := Verb;
        OtherButton.Caption := 'Cancel';
      end;
    stBusy:
      begin
        if Verb = 'Update' then Title.Caption := 'Updating Makhon' + #$2026
        else Title.Caption := 'Installing Makhon' + #$2026;
        OtherButton.Caption := 'Cancel';
      end;
    stDone:
      begin
        VersionLabel.Caption := 'Version: {#AppVersion}';
        Title.Caption := 'Makhon is ready';
        MainButton.Caption := 'Launch';
        OtherButton.Caption := 'Close';
      end;
    stFailed:
      begin
        Title.Caption := 'Makhon wasn' + #$2019 + 't installed';
        MainButton.Caption := 'Try again';
        OtherButton.Caption := 'Close';
      end;
  end;
end;

procedure MainClick(Sender: TObject);
begin
  case Stage of
    stAsk:
      WizardForm.NextButton.OnClick(WizardForm.NextButton);
    stDone:
      begin
        LaunchAfter := True;
        WizardForm.NextButton.OnClick(WizardForm.NextButton);
      end;
    stFailed:
      begin
        WizardForm.BackButton.OnClick(WizardForm.BackButton);
        WizardForm.NextButton.OnClick(WizardForm.NextButton);
      end;
  end;
end;

procedure OtherClick(Sender: TObject);
begin
  if Stage = stDone then
    WizardForm.NextButton.OnClick(WizardForm.NextButton)
  else
    WizardForm.CancelButton.OnClick(WizardForm.CancelButton);
end;

procedure DesktopClick(Sender: TObject);
begin
  if DesktopCheck.Checked then WizardSelectTasks('desktopicon')
  else WizardSelectTasks('!desktopicon');
end;

procedure LaunchClick(Sender: TObject);
begin
  LaunchAfter := LaunchCheck.Checked;
end;

// Keeps the wizard's own buttons working but out of sight: hidden ones would ignore clicks.
procedure ParkWizardButton(Button: TNewButton);
begin
  Button.Left := -ScaleX(2000);
  Button.TabStop := False;
  Button.Default := False;
  Button.Cancel := False;
end;

procedure ParkWizard;
begin
  ParkWizardButton(WizardForm.NextButton);
  ParkWizardButton(WizardForm.CancelButton);
  ParkWizardButton(WizardForm.BackButton);
end;

// Only the window buttons in the title bar, on the same colour as the page.
procedure PlainTitleBar;
var
  Options: TThemeOptions;
  Color: Longword;
begin
  if HighContrastActive then Exit;
  try
    Options.Flags := 3;  // no caption text, no icon
    Options.Mask := 3;
    SetWindowThemeAttribute(WizardForm.Handle, 1, Options, 8);
    Color := Back;       // Windows 11 only; Windows 10 keeps its usual title bar
    DwmSetWindowAttribute(WizardForm.Handle, 35, Color, 4);
  except
    Log('Title bar left as it is: ' + GetExceptionMessage);
  end;
end;

procedure BuildWindow;
var
  Icon: TBitmapImage;
  Input: TGdiplusInput;
  Key, Bullet: String;
begin
  Bullet := #$2022 + ' ';
  PickColours;
  Input.Version := 1;
  GdiplusStartup(Gdiplus, Input, 0);
  Painting := CreateCallback(@Subclass);

  Key := 'Software\Microsoft\Windows\CurrentVersion\Uninstall\' + '{{#AppGuid}}' + '_is1';
  if not RegQueryStringValue(HKCU, Key, 'DisplayVersion', OldVersion) then OldVersion := '';

  WizardForm.Caption := 'Makhon Setup';
  WizardForm.OuterNotebook.Visible := False;
  WizardForm.Bevel.Visible := False;
  WizardForm.ClientWidth := ScaleX(652);
  WizardForm.ClientHeight := ScaleY(390);
  ParkWizard;

  Page := TPanel.Create(WizardForm);
  Page.Parent := WizardForm;
  Page.BevelOuter := bvNone;
  Page.StyleElements := [];
  Page.ParentBackground := False;
  Page.Color := Back;
  Page.SetBounds(0, 0, WizardForm.ClientWidth, WizardForm.ClientHeight);

  Title := AddText(24, 16, 490, 28, '', Ink);
  Title.Font.Name := 'Segoe UI Semibold';
  Title.Height := ScaleY(40);
  AboutLink := AddLink(25, 62, 'Free and open source');
  PublisherLabel := AddText(25, 81, 480, 14, 'Publisher: Indiscreet.studio', Ink);
  VersionLabel := AddText(25, 100, 480, 14, 'Version: {#AppVersion}', Ink);
  if (OldVersion <> '') and (OldVersion <> '{#AppVersion}') then
    VersionLabel.Caption := VersionLabel.Caption + ' (you have ' + OldVersion + ')';

  NeedsLabel := AddText(25, 140, 480, 14, 'Capabilities:', Ink);
  NeedsList := AddText(25, 160, 600, 14,
    Bullet + 'Smooths mouse wheel scrolling in all your apps' + #13#10 +
    Bullet + 'Starts with Windows and runs in the background', SoftInk);
  ErrorLabel := AddText(25, 140, 600, 14, '', Ink);
  ErrorLabel.Height := ScaleY(90);

  Icon := TBitmapImage.Create(WizardForm);
  Icon.Parent := Page;
  Icon.BackColor := clNone;
  Icon.Stretch := True;
  Icon.PngImage := WizardForm.WizardSmallBitmapImage.PngImage;
  Icon.SetBounds(ScaleX(652 - 25 - 90), ScaleY(18), ScaleX(90), ScaleX(90));

  DesktopCheck := AddCheck(235, 'Create a desktop shortcut');
  DesktopCheck.Checked := WizardIsTaskSelected('desktopicon');
  DesktopCheck.OnClick := @DesktopClick;
  LaunchCheck := AddCheck(263, 'Launch when ready');
  LaunchCheck.Checked := True;
  LaunchCheck.OnClick := @LaunchClick;
  LaunchAfter := True;

  StatusLabel := AddText(25, 256, 330, 14, '', Ink);
  Progress := TPanel.Create(WizardForm);
  Progress.Parent := Page;
  Progress.BevelOuter := bvNone;
  Progress.SetBounds(ScaleX(25), ScaleY(280), ScaleX(440), ScaleY(9));

  MainButton := AddButton(375);
  MainButton.Default := True;
  MainButton.OnClick := @MainClick;
  OtherButton := AddButton(507);
  OtherButton.Cancel := True;
  OtherButton.OnClick := @OtherClick;

  NoteIcon := AddText(25, 338, 34, 28, #$EA18, Accent);
  if FontExists('Segoe Fluent Icons') then NoteIcon.Font.Name := 'Segoe Fluent Icons'
  else NoteIcon.Font.Name := 'Segoe MDL2 Assets';
  NoteIcon.Height := ScaleY(34);
  NoteLabel := AddText(68, 334, 559, 14,
    'Installs for you only, so it needs no administrator rights. Makhon collects nothing' + #13#10 +
    'and stays offline unless you turn on updates.', Ink);
  NoteLink := AddLink(344, 353, 'Privacy');

  PaintOurselves(MainButton, KIND_BUTTON);
  PaintOurselves(OtherButton, KIND_BUTTON);
  PaintOurselves(DesktopCheck, KIND_CHECK);
  PaintOurselves(LaunchCheck, KIND_CHECK);
  PaintOurselves(Progress, KIND_PROGRESS);
  PlainTitleBar;
  SetStage(stAsk);
end;

// ---- Following the wizard ----

procedure WindowPageChanged(PageID: Integer);
begin
  ParkWizard;
  case PageID of
    wpPreparing:
      // Also shown for a moment while Makhon is being closed; the message only when that failed.
      if Problem <> '' then
      begin
        ErrorLabel.Caption := Problem;
        SetStage(stFailed);
      end else
      begin
        SetStage(stBusy);
        StatusLabel.Caption := 'Getting ready' + #$2026;
      end;
    wpInstalling:
      begin
        SetStage(stBusy);
        // By now an update has removed files of the old version, so stopping would leave neither.
        // The close button in the title bar follows the wizard's Cancel button.
        if OldVersion <> '' then
        begin
          OtherButton.Enabled := False;
          WizardForm.CancelButton.Enabled := False;
        end;
      end;
    wpFinished: SetStage(stDone);
  else
    SetStage(stAsk);
  end;
  if MainButton.CanFocus then WizardForm.ActiveControl := MainButton
  else if OtherButton.CanFocus then WizardForm.ActiveControl := OtherButton;
end;

procedure WindowProgress(Now, Max: Integer);
begin
  if Max <= 0 then Exit;
  Done := Now;
  Total := Max;
  StatusLabel.Caption := IntToStr(MulDiv(100, Now, Max)) + '%';
  if HighContrastActive then Exit;
  PaintControl(Progress.Handle, KIND_PROGRESS);
end;

procedure CloseWindowPainting;
begin
  if Gdiplus = 0 then Exit;
  if not HighContrastActive then
  begin
    RemoveWindowSubclass(MainButton.Handle, Painting, 1);
    RemoveWindowSubclass(OtherButton.Handle, Painting, 1);
    RemoveWindowSubclass(DesktopCheck.Handle, Painting, 1);
    RemoveWindowSubclass(LaunchCheck.Handle, Painting, 1);
    RemoveWindowSubclass(Progress.Handle, Painting, 1);
  end;
  GdiplusShutdown(Gdiplus);
  Gdiplus := 0;
end;
