Var hUpgradeDialog
Var hUpgradeIntro
Var hUpgradeVersion
Var hUpgradePathLabel
Var hUpgradePath
Var hUpgradeTip

Function PageUpgradeConfirm
  ${If} $PassiveMode = 1
  ${OrIf} $UpdateMode = 1
  ${OrIf} $PreviousInstallDir == ""
    Abort
  ${EndIf}

  !insertmacro MUI_HEADER_TEXT "$(upgradeConfirmHeader)" "$(upgradeConfirmSubHeader)"

  nsDialogs::Create 1018
  Pop $hUpgradeDialog
  ${If} $hUpgradeDialog == error
    Abort
  ${EndIf}

  ${NSD_CreateLabel} 0 0 100% 30u "$(upgradeConfirmIntro)"
  Pop $hUpgradeIntro

  ${If} $ExistingVersion != ""
    ${NSD_CreateLabel} 0 34u 100% 14u "$(upgradeConfirmVersion)"
    Pop $hUpgradeVersion

    ${NSD_CreateLabel} 0 56u 100% 12u "$(upgradeConfirmPathLabel)"
    Pop $hUpgradePathLabel

    ${NSD_CreateText} 0 70u 100% 14u "$INSTDIR"
    Pop $hUpgradePath
    SendMessage $hUpgradePath ${EM_SETREADONLY} 1 0

    ${NSD_CreateLabel} 0 94u 100% 28u "$(upgradeConfirmTip)"
    Pop $hUpgradeTip
  ${Else}
    ${NSD_CreateLabel} 0 38u 100% 12u "$(upgradeConfirmPathLabel)"
    Pop $hUpgradePathLabel

    ${NSD_CreateText} 0 52u 100% 14u "$INSTDIR"
    Pop $hUpgradePath
    SendMessage $hUpgradePath ${EM_SETREADONLY} 1 0

    ${NSD_CreateLabel} 0 76u 100% 28u "$(upgradeConfirmTip)"
    Pop $hUpgradeTip
  ${EndIf}

  nsDialogs::Show
FunctionEnd
