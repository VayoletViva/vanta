if(!('SpectreTest' -as [type])){
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class SpectreTest {
    [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h,int id);
    [DllImport("user32.dll")] public static extern IntPtr GetLastActivePopup(IntPtr h);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint id);
    [DllImport("user32.dll",CharSet=CharSet.Unicode,EntryPoint="SendMessageW")] static extern IntPtr Read(IntPtr h,int msg,int w,StringBuilder b);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,int msg,int w,int l);
    [DllImport("user32.dll")] static extern int GetDpiForWindow(IntPtr h);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h, out Rect rect);
    struct Rect {public int left,top,right,bottom;}
    public static void ClickRestore(IntPtr h) {
        Rect r;
        GetClientRect(h,out r);
        double dpi=GetDpiForWindow(h)/96.0;
        int x=(int)(r.right/2+Math.Min(580*dpi,r.right-56*dpi)/3);
        int y=(int)(r.bottom/2+111*dpi);
        PostMessage(h,513,1,x+(y<<16));
        PostMessage(h,514,0,x+(y<<16));
    }
    public static string Address(IntPtr h) {
        var b=new StringBuilder(1024);
        Read(GetDlgItem(h,1),13,1024,b);
        return b.ToString();
    }
}
'@
}
