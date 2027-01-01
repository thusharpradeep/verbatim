; Verbatim-Setup.exe: installs for the current user, no administrator rights needed.
; Verbatim-Setup.exe /UPDATE /D=<folder> is how the program updates itself: only the progress is
; shown, and the program opens again. /D must come last and has no quotes.
; makensis -DSRC=<folder with Verbatim.exe, engine, ...> -DVERSION=1.0.0 -DOUT=Verbatim-Setup.exe installer/verbatim.nsi
Unicode true
Target amd64-unicode
ManifestDPIAware true
!include MUI2.nsh
!include x64.nsh
!include LogicLib.nsh
!include FileFunc.nsh
Name "Verbatim"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\Verbatim"
InstallDirRegKey HKCU "Software\Verbatim" "Folder"
RequestExecutionLevel user
SetCompressor /SOLID lzma
SetCompressorDictSize 64
VIProductVersion "${VERSION}.0"
VIAddVersionKey ProductName "Verbatim"
VIAddVersionKey FileDescription "Verbatim Setup"
VIAddVersionKey FileVersion "${VERSION}"
VIAddVersionKey ProductVersion "${VERSION}"
VIAddVersionKey LegalCopyright "See THIRD-PARTY.md for the parts by others"
!define UNKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Verbatim"
!define MUI_ICON "${RES}/icon.ico"
!define MUI_UNICON "${RES}/icon.ico"
!define MUI_WELCOMEPAGE_TITLE "Set up Verbatim"
!define MUI_WELCOMEPAGE_TEXT "Verbatim writes down recordings and videos and tells you who said what. It works on this computer only: recordings never leave it.$\r$\n$\r$\nAfter installing, Verbatim opens and downloads its speech files once, about 4 GB. It tells you how long that takes, and you can pause it. If another laptop will do the work, this one does not need them: choose Use another laptop on that page.$\r$\n$\r$\nYou need Windows 10 or 11 (64-bit), 5 GB of free space and 8 GB of memory. 16 GB is better."
Var Update
Var Lock
!define MUI_PAGE_CUSTOMFUNCTION_PRE NotInUpdate
!insertmacro MUI_PAGE_WELCOME
!define MUI_PAGE_CUSTOMFUNCTION_PRE NotInUpdate
!insertmacro MUI_PAGE_DIRECTORY
!define MUI_PAGE_CUSTOMFUNCTION_SHOW UpdateTitle
!insertmacro MUI_PAGE_INSTFILES
!define MUI_PAGE_CUSTOMFUNCTION_PRE NotInUpdate
!define MUI_FINISHPAGE_TITLE "Verbatim is installed"
!define MUI_FINISHPAGE_TEXT "Next, Verbatim opens and downloads the speech files."
!define MUI_FINISHPAGE_RUN "$INSTDIR\Verbatim.exe"
!define MUI_FINISHPAGE_RUN_PARAMETERS "--first"
!define MUI_FINISHPAGE_RUN_TEXT "Open Verbatim and download the speech files"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Function NotInUpdate
  ${If} $Update == 1
    Abort
  ${EndIf}
FunctionEnd
Function UpdateTitle
  ${If} $Update == 1
    !insertmacro MUI_HEADER_TEXT "Updating Verbatim" "It opens again by itself in a moment."
  ${EndIf}
FunctionEnd

!macro CLOSED un
Function ${un}WaitClosed
  StrCpy $1 0
  again:
  IfFileExists "$INSTDIR\Verbatim.exe" 0 done
  ClearErrors
  FileOpen $0 "$INSTDIR\Verbatim.exe" a
  IfErrors 0 free
  ; The program that started the update needs a moment to end.
  ${If} $Update == 1
  ${AndIf} $1 < 40
    IntOp $1 $1 + 1
    Sleep 500
    Goto again
  ${EndIf}
  MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Verbatim is open. Close it, then press Retry." /SD IDCANCEL IDRETRY again
  ${If} $Update == 1
    ClearErrors
    FileOpen $0 "$INSTDIR\Verbatim.exe" a
    ${IfNot} ${Errors}
      FileClose $0
      Exec '"$INSTDIR\Verbatim.exe" --updated'
    ${EndIf}
  ${EndIf}
  Abort
  free:
  FileClose $0
  done:
FunctionEnd
!macroend
!insertmacro CLOSED ""
!insertmacro CLOSED "un."

Function .onInit
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/UPDATE" $R1
  ${IfNot} ${Errors}
    StrCpy $Update 1
  ${EndIf}
  ${IfNot} ${RunningX64}
    MessageBox MB_ICONSTOP "Verbatim needs 64-bit Windows 10 or 11."
    Abort
  ${EndIf}
  ; 40 = AVX2, which the speech engine uses
  System::Call 'kernel32::IsProcessorFeaturePresent(i 40) i .r0'
  ${If} $0 == 0
    MessageBox MB_YESNO|MB_ICONEXCLAMATION "This processor is probably too old for Verbatim (it has no AVX2). Install anyway?" /SD IDYES IDYES +2
    Abort
  ${EndIf}
FunctionEnd

Function .onInstSuccess
  ${If} $Update == 1
    Exec '"$INSTDIR\Verbatim.exe" --updated'
  ${EndIf}
FunctionEnd

; The window is drawn by Microsoft Edge WebView2. Windows 11 has it, some Windows 10 computers do not.
Function WebView
  SetRegView 64
  ReadRegStr $0 HKLM "SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" "pv"
  ${If} $0 == ""
  ${OrIf} $0 == "0.0.0.0"
    ReadRegStr $0 HKCU "Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" "pv"
  ${EndIf}
  ${If} $0 == ""
  ${OrIf} $0 == "0.0.0.0"
    DetailPrint "Getting Microsoft Edge WebView2, which draws the window"
    nsExec::ExecToLog '"$WINDIR\System32\curl.exe" --fail --location --silent --show-error --proto =https --proto-redir =https --output "$PLUGINSDIR\webview2.exe" "https://go.microsoft.com/fwlink/p/?LinkId=2124703"'
    Pop $1
    ${If} $1 == 0
      ExecWait '"$PLUGINSDIR\webview2.exe" /silent /install' $1
    ${EndIf}
    ${If} $1 != 0
      MessageBox MB_ICONEXCLAMATION "Microsoft Edge WebView2 could not be installed. Verbatim needs it. Get it from microsoft.com/edge/webview2, then open Verbatim." /SD IDOK
    ${EndIf}
  ${EndIf}
FunctionEnd

Section
  ${If} $Update == 1
    SetAutoClose true
  ${EndIf}
  Call WaitClosed
  ; Clicking Verbatim meanwhile must not start the half-replaced program: it sees this and ends.
  System::Call 'kernel32::CreateMutex(p 0, i 0, t "VerbatimStudio-single") p .r8'
  StrCpy $Lock $8
  SetOutPath "$INSTDIR"
  ; An update replaces the program and keeps the speech files.
  IfFileExists "$INSTDIR\Verbatim.exe" 0 +2
  RMDir /r "$INSTDIR\engine"
  ; The program itself comes last: if this breaks off, the old one is still there and starts it again.
  File /r /x Verbatim.exe "${SRC}/*.*"
  File "${SRC}/Verbatim.exe"
  InitPluginsDir
  Call WebView
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Verbatim.lnk" "$INSTDIR\Verbatim.exe"
  CreateShortcut "$DESKTOP\Verbatim.lnk" "$INSTDIR\Verbatim.exe"
  WriteRegStr HKCU "Software\Verbatim" "Folder" "$INSTDIR"
  WriteRegStr HKCU "${UNKEY}" "DisplayName" "Verbatim"
  WriteRegStr HKCU "${UNKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNKEY}" "DisplayIcon" "$INSTDIR\Verbatim.exe"
  WriteRegStr HKCU "${UNKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${UNKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNKEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNKEY}" "EstimatedSize" "$0"
  System::Call 'kernel32::CloseHandle(p $Lock)'
SectionEnd

; Only what was installed is removed: never the whole folder, in case other files are in it.
Section "Uninstall"
  Call un.WaitClosed
  RMDir /r "$INSTDIR\engine"
  RMDir /r "$INSTDIR\models"
  Delete "$INSTDIR\Verbatim.exe"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\Practice conversation.wav"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\THIRD-PARTY.md"
  Delete "$INSTDIR\log.txt"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Verbatim.lnk"
  Delete "$DESKTOP\Verbatim.lnk"
  DeleteRegKey HKCU "${UNKEY}"
  DeleteRegKey HKCU "Software\Verbatim"
  MessageBox MB_ICONINFORMATION "Verbatim is removed. Your transcripts are still in$\r$\n$LOCALAPPDATA\Verbatim Studio$\r$\nDelete that folder too if you no longer need them." /SD IDOK
SectionEnd
