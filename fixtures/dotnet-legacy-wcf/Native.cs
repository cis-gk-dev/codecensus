using System;
using System.Runtime.InteropServices;
using Interop.Scanner;
using System.Windows.Forms;
using System.Data.Entity;

namespace Contoso.Billing
{
    public static class Native
    {
        [DllImport("user32.dll")] public static extern int MessageBox(IntPtr h, string t, string c, int o);
        [DllImport("kernel32.dll")] public static extern bool Beep(int f, int d);
        [ComImport, Guid("00000000-0000-0000-0000-000000000046")] interface IFoo { }
    }
}
