; 改自 tauri-bundler 2.9.4 的 nsis/installer.nsi 许可见 LICENSE-tauri
; Copyright 2019-2024 Tauri Programme within The Commons Conservancy
; SPDX-License-Identifier: MIT
;
; 由 cargo xtask build 传入 VERSION FILEVERSION BINARY OUTFILE PLUGINS

Unicode true
ManifestDPIAware true
ManifestDPIAwareness PerMonitorV2
SetCompressor /SOLID lzma
RequestExecutionLevel user

!addplugindir "${PLUGINS}"

!include MUI2.nsh
!include FileFunc.nsh
!include shortcut.nsh

; 与已发布版本一致 否则不能覆盖
!define PRODUCTNAME "TopIsland"
!define MANUFACTURER "an5w1r@163.com"
!define BUNDLEID "cc.azuramc.topisland"
!define MAINBINARY "island-app.exe"
!define UNINST_ROOT "Software\Microsoft\Windows\CurrentVersion\Uninstall"
!define UNINSTKEY "${UNINST_ROOT}\${PRODUCTNAME}"
!define MANUKEY "Software\${MANUFACTURER}"
!define MANUPRODUCTKEY "${MANUKEY}\${PRODUCTNAME}"

!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define STARTUP_APPROVED_KEY "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"

Var PassiveMode
Var UpdateMode
Var NoShortcutMode

Name "${PRODUCTNAME}"
BrandingText "${MANUFACTURER}"
OutFile "${OUTFILE}"

; 仅供选目录页拼接产品名
!define PLACEHOLDER_INSTALL_DIR "placeholder\${PRODUCTNAME}"
InstallDir "${PLACEHOLDER_INSTALL_DIR}"

VIProductVersion "${FILEVERSION}"
VIAddVersionKey "ProductName" "${PRODUCTNAME}"
VIAddVersionKey "FileDescription" "${PRODUCTNAME}"
VIAddVersionKey "LegalCopyright" "${MANUFACTURER}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"

!define MUI_LANGDLL_REGISTRY_ROOT "HKCU"
!define MUI_LANGDLL_REGISTRY_KEY "${MANUPRODUCTKEY}"
!define MUI_LANGDLL_REGISTRY_VALUENAME "Installer Language"

!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
!insertmacro MUI_PAGE_WELCOME

Var ReinstallPageCheck
Page custom PageReinstall PageLeaveReinstall

!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
!insertmacro MUI_PAGE_DIRECTORY

!insertmacro MUI_PAGE_INSTFILES

!define MUI_FINISHPAGE_NOAUTOCLOSE
; 自述复选框改作创建桌面图标
!define MUI_FINISHPAGE_SHOWREADME
!define MUI_FINISHPAGE_SHOWREADME_TEXT "$(createDesktop)"
!define MUI_FINISHPAGE_SHOWREADME_FUNCTION CreateDesktopShortcut
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_FUNCTION RunMainBinary
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipIfPassive
!insertmacro MUI_PAGE_FINISH

!define MUI_PAGE_CUSTOMFUNCTION_PRE un.SkipIfPassive
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "SimpChinese"
LangString addOrReinstall ${LANG_SIMPCHINESE} "添加/重新安装组件"
LangString alreadyInstalled ${LANG_SIMPCHINESE} "已安装"
LangString alreadyInstalledLong ${LANG_SIMPCHINESE} "${PRODUCTNAME} ${VERSION} 已经安装了。选择你想要执行的操作后点击下一步以继续。"
LangString appRunning ${LANG_SIMPCHINESE} "${PRODUCTNAME} 正在运行！请关闭后再试。"
LangString appRunningOkKill ${LANG_SIMPCHINESE} "${PRODUCTNAME} 正在运行！$\n点击确定以终止运行。"
LangString chooseMaintenanceOption ${LANG_SIMPCHINESE} "选择要执行的维护操作。"
LangString chooseHowToInstall ${LANG_SIMPCHINESE} "选择你想要安装 ${PRODUCTNAME} 的方式。"
LangString createDesktop ${LANG_SIMPCHINESE} "创建桌面快捷方式"
LangString deleteData ${LANG_SIMPCHINESE} "是否同时删除用户数据（设置、待办、剪贴板历史等）？"
LangString dontUninstall ${LANG_SIMPCHINESE} "请勿卸载"
LangString failedToKillApp ${LANG_SIMPCHINESE} "无法终止 ${PRODUCTNAME}。请关闭后再试。"
LangString newerVersionInstalled ${LANG_SIMPCHINESE} "有一个更新版本的 ${PRODUCTNAME} 已经安装了！不推荐你安装旧的版本。如果你真的想要安装这个旧的版本，推荐先卸载当前版本。选择你想要执行的操作后点击下一步以继续。"
LangString olderOrUnknownVersionInstalled ${LANG_SIMPCHINESE} "系统中已存在 ${PRODUCTNAME} $R4。推荐先卸载当前版本后再进行安装。选择你想要执行的操作后点击下一步以继续。"
LangString unableToUninstall ${LANG_SIMPCHINESE} "无法卸载！"
LangString uninstallApp ${LANG_SIMPCHINESE} "卸载 ${PRODUCTNAME}"
LangString uninstallBeforeInstalling ${LANG_SIMPCHINESE} "安装前卸载"

!insertmacro MUI_LANGUAGE "English"
LangString addOrReinstall ${LANG_ENGLISH} "Add/Reinstall components"
LangString alreadyInstalled ${LANG_ENGLISH} "Already Installed"
LangString alreadyInstalledLong ${LANG_ENGLISH} "${PRODUCTNAME} ${VERSION} is already installed. Select the operation you want to perform and click Next to continue."
LangString appRunning ${LANG_ENGLISH} "${PRODUCTNAME} is running! Please close it first then try again."
LangString appRunningOkKill ${LANG_ENGLISH} "${PRODUCTNAME} is running!$\nClick OK to kill it"
LangString chooseMaintenanceOption ${LANG_ENGLISH} "Choose the maintenance option to perform."
LangString chooseHowToInstall ${LANG_ENGLISH} "Choose how you want to install ${PRODUCTNAME}."
LangString createDesktop ${LANG_ENGLISH} "Create desktop shortcut"
LangString deleteData ${LANG_ENGLISH} "Also delete user data (settings, tasks, clipboard history, etc.)?"
LangString dontUninstall ${LANG_ENGLISH} "Do not uninstall"
LangString failedToKillApp ${LANG_ENGLISH} "Failed to kill ${PRODUCTNAME}. Please close it first then try again"
LangString newerVersionInstalled ${LANG_ENGLISH} "A newer version of ${PRODUCTNAME} is already installed! It is not recommended that you install an older version. If you really want to install this older version, it's better to uninstall the current version first. Select the operation you want to perform and click Next to continue."
LangString olderOrUnknownVersionInstalled ${LANG_ENGLISH} "${PRODUCTNAME} $R4 is installed on your system. It's recommended that you uninstall the current version before installing. Select the operation you want to perform and click Next to continue."
LangString unableToUninstall ${LANG_ENGLISH} "Unable to uninstall!"
LangString uninstallApp ${LANG_ENGLISH} "Uninstall ${PRODUCTNAME}"
LangString uninstallBeforeInstalling ${LANG_ENGLISH} "Uninstall before installing"

!insertmacro MUI_RESERVEFILE_LANGDLL

; UN 令标号唯一
!macro CloseApp UN
  nsis_tauri_utils::FindProcessCurrentUser "${MAINBINARY}"
  Pop $R0
  ${If} $R0 = 0
    ${IfNot} ${Silent}
    ${AndIf} $PassiveMode <> 1
      MessageBox MB_OKCANCEL "$(appRunningOkKill)" IDOK ${UN}close_kill
      Abort "$(appRunning)"
    ${EndIf}
    ${UN}close_kill:
    nsis_tauri_utils::KillProcessCurrentUser "${MAINBINARY}"
    Pop $R0
    Sleep 500
    ; 2 为进程已自行退出
    ${If} $R0 <> 0
    ${AndIf} $R0 <> 2
      Abort "$(failedToKillApp)"
    ${EndIf}
  ${EndIf}
!macroend

; 引号和结尾反斜杠两种写法都有
!macro NormalizePath VAR
  StrCpy $5 ${VAR} 1
  ${If} $5 == '"'
    StrCpy ${VAR} ${VAR} "" 1
    StrCpy $5 ${VAR} 1 -1
    ${If} $5 == '"'
      StrCpy ${VAR} ${VAR} -1
    ${EndIf}
  ${EndIf}
  StrCpy $5 ${VAR} 1 -1
  ${If} $5 == "\"
    StrCpy ${VAR} ${VAR} -1
  ${EndIf}
!macroend

Function .onInit
  ${GetOptions} $CMDLINE "/P" $PassiveMode
  ${IfNot} ${Errors}
    StrCpy $PassiveMode 1
  ${EndIf}

  ${GetOptions} $CMDLINE "/NS" $NoShortcutMode
  ${IfNot} ${Errors}
    StrCpy $NoShortcutMode 1
  ${EndIf}

  ${GetOptions} $CMDLINE "/UPDATE" $UpdateMode
  ${IfNot} ${Errors}
    StrCpy $UpdateMode 1
  ${EndIf}

  SetShellVarContext current
  SetRegView 64

  ${If} $INSTDIR == "${PLACEHOLDER_INSTALL_DIR}"
    StrCpy $INSTDIR "$LOCALAPPDATA\${PRODUCTNAME}"
    ReadRegStr $4 HKCU "${MANUPRODUCTKEY}" ""
    ${If} $4 != ""
      StrCpy $INSTDIR $4
    ${EndIf}
  ${EndIf}
FunctionEnd

Function SkipIfPassive
  ${IfThen} $PassiveMode = 1 ${|} Abort ${|}
FunctionEnd

Function un.SkipIfPassive
  ${IfThen} $PassiveMode = 1 ${|} Abort ${|}
FunctionEnd

Function PageReinstall
  ReadRegStr $R0 HKCU "${UNINSTKEY}" "UninstallString"
  ${IfThen} $R0 == "" ${|} Abort ${|}

  ReadRegStr $R4 HKCU "${UNINSTKEY}" "DisplayVersion"
  nsis_tauri_utils::SemverCompare "${VERSION}" $R4
  Pop $R0
  ${If} $R0 = 0
    StrCpy $R1 "$(alreadyInstalledLong)"
    StrCpy $R2 "$(addOrReinstall)"
    StrCpy $R3 "$(uninstallApp)"
    !insertmacro MUI_HEADER_TEXT "$(alreadyInstalled)" "$(chooseMaintenanceOption)"
  ${ElseIf} $R0 = 1
    StrCpy $R1 "$(olderOrUnknownVersionInstalled)"
    StrCpy $R2 "$(uninstallBeforeInstalling)"
    StrCpy $R3 "$(dontUninstall)"
    !insertmacro MUI_HEADER_TEXT "$(alreadyInstalled)" "$(chooseHowToInstall)"
  ${Else}
    StrCpy $R1 "$(newerVersionInstalled)"
    StrCpy $R2 "$(uninstallBeforeInstalling)"
    StrCpy $R3 "$(dontUninstall)"
    !insertmacro MUI_HEADER_TEXT "$(alreadyInstalled)" "$(chooseHowToInstall)"
  ${EndIf}

  ${If} $PassiveMode = 1
    Call PageLeaveReinstall
  ${Else}
    nsDialogs::Create 1018
    Pop $R4

    ${NSD_CreateLabel} 0 0 100% 24u $R1
    Pop $R1

    ${NSD_CreateRadioButton} 30u 50u -30u 8u $R2
    Pop $R2
    ${NSD_OnClick} $R2 PageReinstallUpdateSelection

    ${NSD_CreateRadioButton} 30u 70u -30u 8u $R3
    Pop $R3
    ${NSD_OnClick} $R3 PageReinstallUpdateSelection

    ${If} $ReinstallPageCheck <> 2
      SendMessage $R2 ${BM_SETCHECK} ${BST_CHECKED} 0
    ${Else}
      SendMessage $R3 ${BM_SETCHECK} ${BST_CHECKED} 0
    ${EndIf}

    ${NSD_SetFocus} $R2
    nsDialogs::Show
  ${EndIf}
FunctionEnd

Function PageReinstallUpdateSelection
  ${NSD_GetState} $R2 $R1
  ${If} $R1 == ${BST_CHECKED}
    StrCpy $ReinstallPageCheck 1
  ${Else}
    StrCpy $ReinstallPageCheck 2
  ${EndIf}
FunctionEnd

Function PageLeaveReinstall
  ${IfThen} $UpdateMode = 1 ${|} Return ${|}

  ; 首项同版本时是重装 其余是先卸载
  ${NSD_GetState} $R2 $R1
  ${If} $R0 = 0
  ${AndIf} $R1 = 1
    Return
  ${EndIf}
  ${If} $R0 <> 0
  ${AndIf} $R1 <> 1
    Return
  ${EndIf}

  HideWindow
  ClearErrors
  ReadRegStr $4 HKCU "${MANUPRODUCTKEY}" ""
  ReadRegStr $R1 HKCU "${UNINSTKEY}" "UninstallString"
  ${IfThen} $PassiveMode = 1 ${|} StrCpy $R1 "$R1 /P" ${|}
  ExecWait '$R1 _?=$4' $0
  ${IfThen} ${Errors} ${|} StrCpy $0 2 ${|}
  BringToFront

  ; 1 为用户取消
  ${IfThen} $0 = 1 ${|} Abort ${|}
  ${If} $0 <> 0
  ${OrIf} ${FileExists} "$INSTDIR\${MAINBINARY}"
    MessageBox MB_ICONEXCLAMATION "$(unableToUninstall)"
    Abort
  ${EndIf}
FunctionEnd

Function RunMainBinary
  nsis_tauri_utils::RunAsUser "$INSTDIR\${MAINBINARY}" ""
FunctionEnd

Function CreateDesktopShortcut
  CreateShortcut "$DESKTOP\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARY}"
  !insertmacro SetLnkAppUserModelId "$DESKTOP\${PRODUCTNAME}.lnk"
FunctionEnd

Section Install
  ; publisher 改过名 旧位置从卸载键取
  ${If} $INSTDIR == "$LOCALAPPDATA\${PRODUCTNAME}"
  ${AndIfNot} ${FileExists} "$INSTDIR\uninstall.exe"
    ReadRegStr $9 HKCU "${UNINSTKEY}" "InstallLocation"
    !insertmacro NormalizePath $9
    ${If} $9 != ""
    ${AndIf} ${FileExists} "$9\uninstall.exe"
      StrCpy $INSTDIR $9
    ${EndIf}
  ${EndIf}

  !insertmacro CloseApp ""

  SetOutPath $INSTDIR
  File "/oname=${MAINBINARY}" "${BINARY}"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  WriteRegStr HKCU "${MANUPRODUCTKEY}" "" $INSTDIR
  ; MUI_UNGETLANGUAGE 靠此值识别语言
  WriteRegStr HKCU "${MANUPRODUCTKEY}" "Installer Language" $LANGUAGE

  ; Tauri 安装包据此删除改名前的主程序
  WriteRegStr HKCU "${UNINSTKEY}" "MainBinaryName" "${MAINBINARY}"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayName" "${PRODUCTNAME}"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayIcon" "$\"$INSTDIR\${MAINBINARY}$\""
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTKEY}" "Publisher" "${MANUFACTURER}"
  WriteRegStr HKCU "${UNINSTKEY}" "InstallLocation" "$\"$INSTDIR$\""
  WriteRegStr HKCU "${UNINSTKEY}" "UninstallString" "$\"$INSTDIR\uninstall.exe$\""
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K /G=0" $0 $1 $2
  WriteRegDWORD HKCU "${UNINSTKEY}" "EstimatedSize" $0

  ${If} $UpdateMode <> 1
  ${AndIf} $NoShortcutMode <> 1
    CreateShortcut "$SMPROGRAMS\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARY}"
    !insertmacro SetLnkAppUserModelId "$SMPROGRAMS\${PRODUCTNAME}.lnk"
    ; 完成页会被跳过
    ${If} $PassiveMode = 1
    ${OrIf} ${Silent}
      Call CreateDesktopShortcut
    ${EndIf}
  ${EndIf}

  ; 0.0.4 及更早的 WebView2 数据
  RMDir /r "$LOCALAPPDATA\${BUNDLEID}"

  ${IfThen} $PassiveMode = 1 ${|} SetAutoClose true ${|}
SectionEnd

Function .onInstSuccess
  ${If} $PassiveMode = 1
  ${OrIf} ${Silent}
    ${GetOptions} $CMDLINE "/R" $R0
    ${IfNot} ${Errors}
      ${GetOptions} $CMDLINE "/ARGS" $R0
      nsis_tauri_utils::RunAsUser "$INSTDIR\${MAINBINARY}" "$R0"
    ${EndIf}
  ${EndIf}
FunctionEnd

Function un.onInit
  SetShellVarContext current
  SetRegView 64

  !insertmacro MUI_UNGETLANGUAGE

  ${GetOptions} $CMDLINE "/P" $PassiveMode
  ${IfNot} ${Errors}
    StrCpy $PassiveMode 1
  ${EndIf}

  ${GetOptions} $CMDLINE "/UPDATE" $UpdateMode
  ${IfNot} ${Errors}
    StrCpy $UpdateMode 1
  ${EndIf}
FunctionEnd

Section Uninstall
  !insertmacro CloseApp "un."

  ${If} $UpdateMode <> 1
    ; 见 island-services 的 uninstall
    ExecWait '"$INSTDIR\${MAINBINARY}" --uninstall'
  ${EndIf}

  Delete "$INSTDIR\${MAINBINARY}"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"

  ${If} $UpdateMode <> 1
    !insertmacro DeleteAppUserModelId

    !insertmacro IsShortcutTarget "$SMPROGRAMS\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARY}"
    Pop $0
    ${If} $0 = 1
      !insertmacro UnpinShortcut "$SMPROGRAMS\${PRODUCTNAME}.lnk"
      Delete "$SMPROGRAMS\${PRODUCTNAME}.lnk"
    ${EndIf}

    !insertmacro IsShortcutTarget "$DESKTOP\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARY}"
    Pop $0
    ${If} $0 = 1
      !insertmacro UnpinShortcut "$DESKTOP\${PRODUCTNAME}.lnk"
      Delete "$DESKTOP\${PRODUCTNAME}.lnk"
    ${EndIf}

    DeleteRegValue HKCU "${RUN_KEY}" "${PRODUCTNAME}"
  ${EndIf}

  DeleteRegKey HKCU "${UNINSTKEY}"

  ; 自更新拉起的卸载不提示不动数据
  ${IfNot} ${Silent}
  ${AndIf} $PassiveMode <> 1
  ${AndIf} $UpdateMode <> 1
    ; 自启值名见 autolaunch.rs
    DeleteRegValue HKCU "${RUN_KEY}" "${BUNDLEID}"
    DeleteRegValue HKCU "${STARTUP_APPROVED_KEY}" "${BUNDLEID}"
    ; 0.0.2 前自启值名是产品名
    DeleteRegValue HKCU "${STARTUP_APPROVED_KEY}" "${PRODUCTNAME}"

    MessageBox MB_YESNO|MB_ICONQUESTION "$(deleteData)" IDNO skipData
      DeleteRegKey HKCU "${MANUPRODUCTKEY}"
      DeleteRegKey /ifempty HKCU "${MANUKEY}"
      RMDir /r "$APPDATA\top-island"
      RMDir /r "$LOCALAPPDATA\${BUNDLEID}"
    skipData:
  ${EndIf}

  ${If} $PassiveMode = 1
  ${OrIf} $UpdateMode = 1
    SetAutoClose true
  ${EndIf}
SectionEnd
