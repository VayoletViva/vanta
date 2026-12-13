param([long]$Handle)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$root=[Windows.Automation.AutomationElement]::FromHandle([IntPtr]$Handle)
$scope=[Windows.Automation.TreeScope]::Descendants
$prop=[Windows.Automation.AutomationElement]::ControlTypeProperty
$document=[Windows.Automation.PropertyCondition]::new($prop,[Windows.Automation.ControlType]::Document)
$hyperlink=[Windows.Automation.PropertyCondition]::new($prop,[Windows.Automation.ControlType]::Hyperlink)
# The accessibility tree may still be initializing after the first UIA call.
for($attempt=0;$attempt -lt 4;$attempt++){
    if($attempt){Start-Sleep -Milliseconds 750}
    try{
        $doc=$root.FindFirst($scope,$document)
        if(!$doc){continue}
        foreach($link in $doc.FindAll($scope,$hyperlink)){
            if($link.Current.Name -match 'Rust Programming Language|rust-lang\.org'){return 'verified'}
        }
    }catch [Windows.Automation.ElementNotAvailableException]{continue}
}
'unverified'
