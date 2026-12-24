; Per-user settings are shared with preferences.rs, independent of $INSTDIR.
!include nsDialogs.nsh
!define LUNA_PREFS "Software\Luna\Preferences"
Var LunaRoot
Var LunaLanguage
Var LunaRootBox
Var LunaLanguageBox

!macro LunaStrings ID TITLE AUTO WORK HINT BROWSE ERROR
  LangString LunaTitle ${ID} "${TITLE}"
  LangString LunaAuto ${ID} "${AUTO}"
  LangString LunaWork ${ID} "${WORK}"
  LangString LunaHint ${ID} "${HINT}"
  LangString LunaBrowse ${ID} "${BROWSE}"
  LangString LunaError ${ID} "${ERROR}"
!macroend
!insertmacro LunaStrings 1033 "Luna interface language" "Use system language" "Working folder" "New projects and the assistant folder go here. Existing files stay in place." "Browse..." "Select a writable folder with an absolute path."
!insertmacro LunaStrings 2052 "Luna 界面语言" "跟随系统" "工作目录" "新项目和 assistant 文件夹会创建在这里。已有项目不会移动。" "浏览..." "请选择可写的绝对路径。"
!insertmacro LunaStrings 1041 "Luna の表示言語" "システムに合わせる" "作業フォルダー" "新規プロジェクトと assistant フォルダーをここに作成します。既存のファイルは移動しません。" "参照..." "書き込み可能なフォルダーを絶対パスで指定してください。"
!insertmacro LunaStrings 1042 "Luna 표시 언어" "시스템 언어 사용" "작업 폴더" "새 프로젝트와 assistant 폴더가 여기에 생성됩니다. 기존 파일은 이동하지 않습니다." "찾아보기..." "쓰기 가능한 폴더의 절대 경로를 선택하세요."
!insertmacro LunaStrings 1036 "Langue de Luna" "Langue du système" "Dossier de travail" "Les nouveaux projets et le dossier assistant seront créés ici. Les fichiers existants restent en place." "Parcourir..." "Choisissez un chemin absolu accessible en écriture."
!insertmacro LunaStrings 1031 "Anzeigesprache von Luna" "Systemsprache" "Arbeitsordner" "Neue Projekte und der Ordner assistant werden hier angelegt. Bestehende Dateien bleiben an ihrem Ort." "Suchen..." "Wählen Sie einen beschreibbaren Ordner mit absolutem Pfad."
!insertmacro LunaStrings 1034 "Idioma de Luna" "Idioma del sistema" "Carpeta de trabajo" "Los nuevos proyectos y la carpeta assistant se crearán aquí. Los archivos existentes no se moverán." "Examinar..." "Elige una ruta absoluta con permiso de escritura."
!insertmacro LunaStrings 1046 "Idioma do Luna" "Idioma do sistema" "Pasta de trabalho" "Novos projetos e a pasta assistant serão criados aqui. Os arquivos existentes não serão movidos." "Procurar..." "Escolha um caminho absoluto com permissão de gravação."

; The standard Tauri directory page still owns the executable location.
Page custom LunaOptions LunaOptionsLeave
Function LunaBrowseFolder
  Pop $0
  ${NSD_GetText} $LunaRootBox $0
  nsDialogs::SelectFolderDialog "$(LunaWork)" "$0"
  Pop $0
  ${If} $0 != error
    ${NSD_SetText} $LunaRootBox "$0"
  ${EndIf}
FunctionEnd

!macro LunaLanguageChoices OP
  !insertmacro ${OP} "zh" "简体中文" 2052
  !insertmacro ${OP} "en" "English" 1033
  !insertmacro ${OP} "ja" "日本語" 1041
  !insertmacro ${OP} "ko" "한국어" 1042
  !insertmacro ${OP} "fr" "Français" 1036
  !insertmacro ${OP} "de" "Deutsch" 1031
  !insertmacro ${OP} "es" "Español" 1034
  !insertmacro ${OP} "pt" "Português (Brasil)" 1046
!macroend

!macro LunaOption CODE LABEL LCID
  ${NSD_CB_AddString} $LunaLanguageBox "${LABEL}"
  ${If} $LunaLanguage == "${CODE}"
    ${NSD_CB_SelectStringExact} $LunaLanguageBox "${LABEL}"
  ${ElseIf} $LunaLanguage == ""
  ${AndIf} $LANGUAGE == ${LCID}
  ${AndIf} $1 != $2
    ; A different setup language is a useful default on the first install.
    ${NSD_CB_SelectStringExact} $LunaLanguageBox "${LABEL}"
  ${EndIf}
!macroend

!macro LunaReadOption CODE LABEL LCID
  ${If} $0 == "${LABEL}"
    StrCpy $LunaLanguage "${CODE}"
  ${EndIf}
!macroend

Function LunaOptions
  Call SkipIfPassive
  ${GetParameters} $0
  ${GetOptions} $0 "/UPDATE" $1
  ${IfNot} ${Errors}
    Abort
  ${EndIf}
  ${If} $LunaRoot == ""
    ReadRegStr $LunaRoot HKCU "${LUNA_PREFS}" "Workspace"
    ${If} $LunaRoot == ""
      StrCpy $LunaRoot "$DOCUMENTS\Luna\Projects"
    ${EndIf}
    ReadRegStr $LunaLanguage HKCU "${LUNA_PREFS}" "Language"
  ${EndIf}
  nsDialogs::Create 1018
  Pop $0
  ${If} $0 == error
    Abort
  ${EndIf}
  !insertmacro MUI_HEADER_TEXT "Luna" "$(LunaTitle) · $(LunaWork)"
  ${NSD_CreateLabel} 0 1u 100% 12u "$(LunaTitle)"
  Pop $0
  ${NSD_CreateDropList} 0 16u 100% 100u ""
  Pop $LunaLanguageBox
  ${NSD_CB_AddString} $LunaLanguageBox "$(LunaAuto)"
  ${NSD_CB_SetSelectionIndex} $LunaLanguageBox 0
  System::Call 'kernel32::GetUserDefaultUILanguage() i.r1'
  IntOp $1 $1 & 0x3ff
  IntOp $2 $LANGUAGE & 0x3ff
  !insertmacro LunaLanguageChoices LunaOption
  ${NSD_CreateLabel} 0 49u 100% 12u "$(LunaWork)"
  Pop $0
  ${NSD_CreateDirRequest} 0 64u -64u 14u "$LunaRoot"
  Pop $LunaRootBox
  ${NSD_CreateBrowseButton} -60u 63u 60u 16u "$(LunaBrowse)"
  Pop $0
  ${NSD_OnClick} $0 LunaBrowseFolder
  ${NSD_CreateLabel} 0 88u 100% 43u "$(LunaHint)"
  Pop $0
  nsDialogs::Show
FunctionEnd

Function LunaOptionsLeave
  ${NSD_GetText} $LunaRootBox $LunaRoot
  ${NSD_GetText} $LunaLanguageBox $0
  StrCpy $LunaLanguage "auto"
  !insertmacro LunaLanguageChoices LunaReadOption
  ${GetRoot} "$LunaRoot" $0
  StrCmp $0 "" invalid
  ClearErrors
  CreateDirectory "$LunaRoot"
  IfErrors invalid
  GetTempFileName $1 "$LunaRoot"
  IfErrors invalid
  Delete "$1"
  Return
invalid:
  MessageBox MB_ICONEXCLAMATION|MB_OK "$(LunaError)"
  Abort
FunctionEnd

!macro NSIS_HOOK_POSTINSTALL
  ; Silent installs and in-place updates must not reset preferences.
  ${If} $LunaRoot != ""
    WriteRegStr HKCU "${LUNA_PREFS}" "Workspace" "$LunaRoot"
    WriteRegStr HKCU "${LUNA_PREFS}" "Language" "$LunaLanguage"
  ${EndIf}
!macroend
