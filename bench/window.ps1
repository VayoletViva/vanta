if(!('VantaWindowTest' -as [type])){
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class VantaWindowTest {
    [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h,int id);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr h,int msg,int w,string s);
    [DllImport("user32.dll",CharSet=CharSet.Unicode,EntryPoint="SendMessageW")] public static extern IntPtr Read(IntPtr h,int msg,int w,StringBuilder b);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,int msg,int w,int l);
    [DllImport("user32.dll")] public static extern int GetDpiForWindow(IntPtr h);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h, out Rect rect);
    struct Rect {public int left,top,right,bottom;}
    public static int Width(IntPtr h) {Rect r; GetClientRect(h,out r);return r.right;}
    public static int Height(IntPtr h) {Rect r; GetClientRect(h,out r);return r.bottom;}
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h,IntPtr dc,uint flags);
}
'@
}
function Wait-VantaAddress([string]$Expected){
    for($i=0;$i -lt 100;$i++){
        $b=[Text.StringBuilder]::new(1024)
        $null=[VantaWindowTest]::Read($edit,13,1024,$b)
        if($b.ToString() -ceq $Expected){return}
        Start-Sleep -Milliseconds 100
    }
    throw "Expected '$Expected', got '$b'"
}
function Open-VantaAddress([string]$Value){
    $null=[VantaWindowTest]::SendMessage($edit,12,0,$Value)
    $null=[VantaWindowTest]::PostMessage($edit,256,13,0)
    Wait-VantaAddress "https://$Value"
    Start-Sleep -Milliseconds 800
}
function Invoke-VantaClick([int]$X,[int]$Y){
    $point=([int]($X*$scale)) + (([int]($Y*$scale)) -shl 16)
    $null=[VantaWindowTest]::PostMessage($window,513,1,$point)
    $null=[VantaWindowTest]::PostMessage($window,514,0,$point)
}

