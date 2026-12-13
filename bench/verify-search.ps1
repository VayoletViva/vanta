param([long]$Handle)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$root=[Windows.Automation.AutomationElement]::FromHandle([IntPtr]$Handle)
$scope=[Windows.Automation.TreeScope]::Descendants
$prop=[Windows.Automation.AutomationElement]::ControlTypeProperty
$doc=$root.FindFirst($scope,[Windows.Automation.PropertyCondition]::new($prop,[Windows.Automation.ControlType]::Document))
if(!$doc){return 'unverified'}
$links=$doc.FindAll($scope,[Windows.Automation.PropertyCondition]::new($prop,[Windows.Automation.ControlType]::Hyperlink))
foreach($link in $links){
    if($link.Current.Name -match 'Rust Programming Language|rust-lang\.org'){return 'verified'}
}
'unverified'
