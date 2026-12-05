param([Parameter(Mandatory=$true)][string]$Executable)
$ErrorActionPreference='Stop'
# Capture only the test process's client area. Only type while the test window owns keyboard focus.
Add-Type -ReferencedAssemblies System.Drawing,System.Windows.Forms -TypeDefinition @"
using System;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Threading;
public class MardiqFrames {
 [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr window,IntPtr dc,uint flags);
 [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr window,out RECT r);
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
 [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h,IntPtr pid);
 [DllImport("user32.dll")] static extern bool AttachThreadInput(uint a,uint b,bool attach);
 [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr h);
 public static void FocusOwned(IntPtr h){
   uint me=GetCurrentThreadId(),front=GetWindowThreadProcessId(GetForegroundWindow(),IntPtr.Zero);
   bool attached=front!=0&&front!=me&&AttachThreadInput(me,front,true);
   try{SetForegroundWindow(h);}finally{if(attached)AttachThreadInput(me,front,false);}
 }
 [StructLayout(LayoutKind.Explicit,Size=40)] struct Input{[FieldOffset(0)] public uint type;[FieldOffset(8)] public ushort vk;[FieldOffset(12)] public uint flags;}
 [DllImport("user32.dll")] static extern uint SendInput(uint count,Input[] inputs,int size);
 [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
 struct RECT {public int L,T,R,B;}
 public static long Sample(IntPtr window) {
    RECT r;if(!GetClientRect(window,out r)||r.R<500||r.B<300)return 0;
    using(var image=new Bitmap(r.R,r.B,PixelFormat.Format32bppArgb)){
      using(var g=Graphics.FromImage(image)){var dc=g.GetHdc();PrintWindow(window,dc,3);g.ReleaseHdc(dc);}
      var bounds=new Rectangle((int)(r.R*.38),(int)(r.B*.20),(int)(r.R*.32),(int)(r.B*.16));
      var data=image.LockBits(bounds,ImageLockMode.ReadOnly,PixelFormat.Format32bppArgb);
      int hash=17,ink=0,paper=0;
      var row=new byte[bounds.Width*4];
      for(int y=0;y<bounds.Height;y+=2){
        Marshal.Copy(IntPtr.Add(data.Scan0,y*data.Stride),row,0,row.Length);
        for(int x=0;x<row.Length;x+=8){int v=row[x+1];if(v<130)ink++;if(v>200)paper++;unchecked{hash=31*hash+(v>>3);}}
      }
      image.UnlockBits(data);return ink>35&&paper>120 ? (long)(uint)hash+1 : 0;
    }
 }
 public static double Ready(Process p,Stopwatch sw) {
   while(sw.ElapsedMilliseconds<20000){p.Refresh();if(p.HasExited)throw new Exception("Test process exited");if(p.MainWindowHandle!=IntPtr.Zero&&Sample(p.MainWindowHandle)!=0)return sw.Elapsed.TotalMilliseconds;Thread.Sleep(2);}
   throw new Exception("No document paint observed");
 }
 public static double Edit(IntPtr h,bool erase) {
    if(GetForegroundWindow()!=h)throw new Exception("Test window lost keyboard focus");var before=Sample(h);var sw=Stopwatch.StartNew();ushort vk=(ushort)(erase?8:0x58);var keys=new[]{new Input{type=1,vk=vk},new Input{type=1,vk=vk,flags=2}};if(SendInput(2,keys,40)!=2)throw new Exception("Input failed");
    while(sw.ElapsedMilliseconds<3000){var after=Sample(h);if(after!=0&&after!=before)return sw.Elapsed.TotalMilliseconds;}
    throw new Exception("No changed frame observed");
 }
}
"@
[MardiqFrames]::SetProcessDPIAware()|Out-Null
$root=Join-Path $env:TEMP ("Mardiq-bench-"+[guid]::NewGuid())
New-Item $root -ItemType Directory|Out-Null
$env:MARDIQ_DATA_DIR=Join-Path $root "profile"
$env:MARDIQ_UPDATE='off'
function Trial($kb,$edit) {
    $file=Join-Path $root "guide-$kb.md"
    $body="# Performance reference document"+[Environment]::NewLine+[Environment]::NewLine
    $part="A technical guide with **strong text**, [links](./ref.md) and inline code. The remainder of this paragraph keeps the text layout representative of a README."+[Environment]::NewLine+[Environment]::NewLine
    [IO.File]::WriteAllText($file, $body+$part*([int][Math]::Ceiling($kb*1024/$part.Length)))
    $info=New-Object Diagnostics.ProcessStartInfo
    $info.FileName=$Executable
    $info.UseShellExecute=$false
    $info.Arguments='--edit --line 1 --column 3 -- "'+$file+'"'
    $sw=[Diagnostics.Stopwatch]::StartNew()
    $p=[Diagnostics.Process]::Start($info)
    try {
        $ready=[MardiqFrames]::Ready($p,$sw)
        if(!$edit){return $ready}
        [MardiqFrames]::FocusOwned($p.MainWindowHandle)
        Start-Sleep -Milliseconds 250
        $samples=1..30|ForEach-Object{
            $p.Refresh()
            if($p.HasExited){throw "Editor exited during sample $_ (exit code $($p.ExitCode))"}
            if([MardiqFrames]::GetForegroundWindow() -ne $p.MainWindowHandle){
                [MardiqFrames]::FocusOwned($p.MainWindowHandle)
                Start-Sleep -Milliseconds 180
            }
            if([MardiqFrames]::GetForegroundWindow() -ne $p.MainWindowHandle){throw "Sample $_ needs the test window in the foreground (expected $($p.MainWindowHandle), visible $([MardiqFrames]::GetForegroundWindow()))."}
            $duration=[MardiqFrames]::Edit($p.MainWindowHandle,($_%2 -eq 0))
            Start-Sleep -Milliseconds 60
            $duration
        }
        $sorted=@($samples|Sort-Object)
        Write-Output ("1 MiB input to captured frame (30 edits): median {0:N1} ms, p95 {1:N1} ms" -f $sorted[14],$sorted[28])
    } finally {if(!$p.HasExited){$p.Kill();$p.WaitForExit()}}
}
try{
    $first=Trial 100 $false
    $warm=@(1..5|ForEach-Object{Trial 100 $false}|Sort-Object)
    Write-Output ("100 KiB process start to captured document: first {0:N1} ms, warm median {1:N1} ms" -f $first,$warm[2])
    Trial 1024 $true
}finally{Remove-Item -Recurse -Force -LiteralPath $root}
