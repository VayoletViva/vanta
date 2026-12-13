if(!('VantaGroup' -as [type])){
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.ComponentModel;
public static class VantaGroup {
    [StructLayout(LayoutKind.Sequential,CharSet=CharSet.Unicode)]
    struct Entry {
        public uint size,usage,id;
        public IntPtr heap;
        public uint module,threads,parent;
        public int priority;
        public uint flags;
        [MarshalAs(UnmanagedType.ByValTStr,SizeConst=260)]public string exe;
    }
    [StructLayout(LayoutKind.Sequential)]
    struct Counters {
        public uint cb,faults;
        public ulong peak,ws,a,b,c,d,e,f,commit,resident,shared;
    }
    [DllImport("kernel32",SetLastError=true)]static extern IntPtr CreateToolhelp32Snapshot(uint f,uint id);
    [DllImport("kernel32",SetLastError=true)]static extern bool Process32FirstW(IntPtr h,ref Entry e);
    [DllImport("kernel32",SetLastError=true)]static extern bool Process32NextW(IntPtr h,ref Entry e);
    [DllImport("kernel32",SetLastError=true)]static extern bool CloseHandle(IntPtr h);
    [DllImport("kernel32",SetLastError=true)]static extern bool K32GetProcessMemoryInfo(IntPtr h,ref Counters c,uint size);
    [DllImport("kernel32",SetLastError=true)]static extern IntPtr OpenProcess(uint access,bool inherit,int pid);
    [DllImport("kernel32",SetLastError=true)]static extern bool GetProcessTimes(IntPtr h,out long created,out long exited,out long kernel,out long user);
    public static long[] ReadForGecko(int id){
        // PROCESS_QUERY_LIMITED_INFORMATION only. Never request process control.
        var h=OpenProcess(0x1000,false,id);
        if(h==IntPtr.Zero)throw new Win32Exception(Marshal.GetLastWin32Error(),$"Cannot query Gecko PID {id}");
        try{
            var c=new Counters();c.cb=(uint)Marshal.SizeOf(c);
            if(!K32GetProcessMemoryInfo(h,ref c,c.cb))throw new Win32Exception(Marshal.GetLastWin32Error(),$"No memory counters for PID {id}");
            long created,exited,kernel,user;
            if(!GetProcessTimes(h,out created,out exited,out kernel,out user))throw new Win32Exception();
            if((c.resident==0 && c.ws!=0) || c.resident>c.ws)
                throw new Exception($"Invalid Gecko sample PID {id}");
            return new long[]{(long)c.resident,(long)c.commit,(long)c.ws,kernel+user,c.faults,created};
        }finally{CloseHandle(h);}
    }
    public static int[] Tree(int root){
        var h=CreateToolhelp32Snapshot(2,0);
        if(h==new IntPtr(-1))throw new Win32Exception();
        var edges=new List<Entry>();
        try{
            Entry e=new Entry();e.size=(uint)Marshal.SizeOf(e);
            if(!Process32FirstW(h,ref e))throw new Win32Exception();
            do{edges.Add(e);}while(Process32NextW(h,ref e));
            if(Marshal.GetLastWin32Error()!=18)throw new Win32Exception();
        }finally{CloseHandle(h);}
        var ids=new List<int>{root};
        for(int i=0;i<ids.Count;i++)foreach(var e in edges)
            if(e.parent==ids[i]&&!ids.Contains((int)e.id))ids.Add((int)e.id);
        return ids.ToArray();
    }
    public static long[] Read(int id){
        using(var p=Process.GetProcessById(id)){
            var c=new Counters();c.cb=(uint)Marshal.SizeOf(c);
            if(!K32GetProcessMemoryInfo(p.Handle,ref c,c.cb))throw new Win32Exception();
            if((c.resident==0&&c.ws!=0)||c.resident>c.ws)throw new Exception($"Unavailable private WS for {p.ProcessName} PID {id}: private={c.resident}, WS={c.ws}");
            return new long[]{(long)c.resident,(long)c.commit,(long)c.ws,p.TotalProcessorTime.Ticks,c.faults};
        }
    }
}
'@
}
function Get-OvermatchMedian([double[]]$Values){
    [array]::Sort($Values)
    ($Values[($Values.Count-1) -shr 1]+$Values[$Values.Count -shr 1])/2
}
function Measure-VantaGroup([string]$Case,[int]$Count=5,[int]$Interval=400,[switch]$Gecko){
    $last=@{}
    $skipped=0
    $cpu=0
    $faults=0L
    $clock=[Diagnostics.Stopwatch]::StartNew()
    $samples=foreach($k in 0..$Count){
        if($k){Start-Sleep -Milliseconds $Interval}
        for($attempt=0;$attempt -lt 12;$attempt++){
            try{
                $ids=[VantaGroup]::Tree($p.Id)
                $now=@{};$ws=0L;$private=0L;$commit=0L;$nonresident=@()
                foreach($id in $ids){
                    if($Gecko){$m=[VantaGroup]::ReadForGecko($id)}
                    else{$m=[VantaGroup]::Read($id)}
                    if(!$m[2]){
                        if($id -eq $p.Id){throw 'Root process has no working set'}
                        # A zero total WS bounds private WS to zero. Still count commit and CPU.
                        $nonresident+=@{pid=$id;privateBytes=$m[1];process=(Get-Process -Id $id -ErrorAction Stop).ProcessName}
                    }
                    $private+=$m[0];$commit+=$m[1];$ws+=$m[2];$now[$id]=$m
                }
                break
            } catch {
                if($attempt -eq 11){throw}
                $skipped++
                Start-Sleep -Milliseconds 150
            }
        }
        foreach($id in $ids){
            if($last.ContainsKey($id) -and (!$Gecko -or $last[$id][5] -eq $now[$id][5])){
                $cpu+=[Math]::Max(0L,[long]($now[$id][3]-$last[$id][3]))
                $faults+=[Math]::Max(0L,[long]($now[$id][4]-$last[$id][4]))
            }
        }
        $last=$now
        [pscustomobject]@{ms=$clock.ElapsedMilliseconds;pids=$ids;privateWS=$private;privateBytes=$commit;sumWS=$ws;zeroWS=$nonresident}
    }
    [pscustomobject]@{
        scenario=$Case;retries=$skipped
        privateWS=Get-OvermatchMedian $samples.privateWS
        privateBytes=Get-OvermatchMedian $samples.privateBytes
        sumWS=Get-OvermatchMedian $samples.sumWS
        peakPrivateWS=($samples.privateWS|Measure-Object -Maximum).Maximum
        peakPrivateBytes=($samples.privateBytes|Measure-Object -Maximum).Maximum
        # Includes soft faults. Deltas only for PIDs present in adjacent samples.
        pageFaults=$faults
        lastProcesses=@(foreach($id in $last.Keys){
            [pscustomobject]@{pid=$id;privateWS=$last[$id][0];privateBytes=$last[$id][1]}
        })
        cpuOneCorePercent=$cpu/10000/($samples[-1].ms-$samples[0].ms)*100
        maxProcesses=($samples|ForEach-Object {$_.pids.Count}|Measure-Object -Maximum).Maximum
        samples=$samples
    }
}
