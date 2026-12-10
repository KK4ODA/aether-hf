; Aether FM Bench's installer hooks (tauri.conf.json: bundle > windows > nsis > installerHooks).
;
; An update's installer starts while the bench that launched it is still exiting, and Tauri's
; own check stops the installer at the first refusal to close ("Failed to kill"; Aether HF's
; hooks.nsh has the history). Before the installer replaces the program it waits for the old
; copy to let go: 20 s when nobody is there to ask (an update, a passive or silent run), two
; seconds otherwise. A file still held then is renamed to aether-fm-bench.exe.old, which
; Windows allows for a program in use, and the bench deletes it at its next start. The bench
; holds no radio when it is updated: it refuses to install while a run is under way, and a
; closed keying line is a released one.

!define /ifndef FMB_POLL_MS 250
!define /ifndef FMB_UNATTENDED_MS 20000
!define /ifndef FMB_GLANCE_MS 2000
!define /ifndef ERROR_MORE_DATA 234

; How many processes hold `path` open, into `out` (0 when the Restart Manager cannot say).
; Uses $0-$3 and $9.
!macro FMB_HOLDERS path out
  StrCpy ${out} 0
  !insertmacro RestartManager_StartSession $9
  ${If} $9 != ""
    !insertmacro RestartManager_RegisterFile $9 "${path}"
    ${If} $0 = 0
      System::Call 'RSTRTMGR::RmGetList(i r9, *i .r1, *i 0 r2, p 0, *i .r3) i .r0'
      ${If} $0 = ${ERROR_MORE_DATA}
        StrCpy ${out} $1
      ${EndIf}
    ${EndIf}
    !insertmacro RestartManager_EndSession $9
  ${EndIf}
!macroend

; Wait for the program to let go of its file, then set it aside if it has not.
!macro FMB_LET_GO
  Push $0
  Push $1
  Push $2
  Push $3
  Push $6
  Push $7
  Push $8
  Push $9
  StrCpy $8 ${FMB_GLANCE_MS}
  ${If} $UpdateMode = 1
  ${OrIf} $PassiveMode = 1
  ${OrIf} ${Silent}
    StrCpy $8 ${FMB_UNATTENDED_MS}
  ${EndIf}
  StrCpy $7 0
  ${If} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
    StrCpy $6 0
    ${Do}
      !insertmacro FMB_HOLDERS "$INSTDIR\${MAINBINARYNAME}.exe" $7
      ${If} $7 = 0
      ${OrIf} $6 >= $8
        ${ExitDo}
      ${EndIf}
      Sleep ${FMB_POLL_MS}
      IntOp $6 $6 + ${FMB_POLL_MS}
    ${Loop}
  ${EndIf}
  ${If} $7 > 0
    Delete "$INSTDIR\${MAINBINARYNAME}.exe.old"
    Rename "$INSTDIR\${MAINBINARYNAME}.exe" "$INSTDIR\${MAINBINARYNAME}.exe.old"
    DetailPrint "${PRODUCTNAME} was still running; its old file is set aside and goes at its next start."
  ${EndIf}
  Pop $9
  Pop $8
  Pop $7
  Pop $6
  Pop $3
  Pop $2
  Pop $1
  Pop $0
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro FMB_LET_GO
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro FMB_LET_GO
!macroend

!macro NSIS_HOOK_POSTINSTALL
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  Delete "$INSTDIR\${MAINBINARYNAME}.exe.old"
!macroend
