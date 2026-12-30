// make-programs.cs : compiled by make-programs.ps1 (C# 5, .NET Framework 4: part of every Windows 10 and 11).
// Makes programs out of the pack on this PC and a file that holds changes alone. Nothing of the pack is in that file.
using System;
using System.Collections.Generic;
using System.IO;
using System.IO.MemoryMappedFiles;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using System.Threading;

namespace Ours {
[ComImport, Guid("8BA5FB08-5195-40e2-AC58-0D989C3A0102"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IBlob { [PreserveSig] IntPtr At(); [PreserveSig] UIntPtr Size(); }
[ComImport, Guid("CEDB484A-D4E9-445A-B991-CA21CA157DC2"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IResult { [PreserveSig] int Status(out int s); [PreserveSig] int Result(out IBlob b); [PreserveSig] int Errors(out IBlob b); }
// (The slots nobody calls are there for their place.)
[ComImport, Guid("8c210bf3-011f-4422-8d70-6f9acb8db617"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface ICompiler { void Compile_(); void Preprocess_(); [PreserveSig] int Disassemble(IBlob source, out IBlob text); }
[ComImport, Guid("091f7a26-1c1f-4948-904b-e6e3a8a771d5"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IAssembler { [PreserveSig] int Assemble(IBlob text, out IResult r); }
[ComImport, Guid("a6e82bd2-1fd7-4826-9811-2857e797f49a"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IValidator { [PreserveSig] int Validate(IBlob container, uint flags, out IResult r); }
[ComImport, Guid("e5204dc7-d18c-4c3c-bdfb-851673980fe7"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface ILibrary { void SetMalloc_(); void FromBlob_(); void FromFile_(); void Pinned_(); [PreserveSig] int Copy(IntPtr at, uint size, uint page, out IBlob b); }

/// Microsoft's DirectX Shader Compiler, one of these a thread.
public sealed class Dxc {
    [DllImport("kernel32", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr LoadLibraryEx(string name, IntPtr no, uint flags);
    [DllImport("kernel32", CharSet = CharSet.Ansi, ExactSpelling = true)] static extern IntPtr GetProcAddress(IntPtr module, string name);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int Create([In] ref Guid clsid, [In] ref Guid iid, [MarshalAs(UnmanagedType.IUnknown)] out object made);
    static Create create;
    public static void Load(string dll) {
        dll = Path.GetFullPath(dll);
        string signer = Path.Combine(Path.GetDirectoryName(dll), "dxil.dll");
        if (File.Exists(signer)) LoadLibraryEx(signer, IntPtr.Zero, 8);
        IntPtr m = LoadLibraryEx(dll, IntPtr.Zero, 8); // (with its own folder searched for what it needs)
        if (m == IntPtr.Zero) throw new Exception(dll + " does not load (error " + Marshal.GetLastWin32Error() + ")");
        create = (Create)Marshal.GetDelegateForFunctionPointer(GetProcAddress(m, "DxcCreateInstance"), typeof(Create));
    }
    static object New(string clsid, Type of) {
        Guid c = new Guid(clsid), i = of.GUID; object o;
        int e = create(ref c, ref i, out o); if (e != 0) throw new Exception("the shader compiler has no " + of.Name + " (0x" + e.ToString("x8") + ")");
        return o;
    }
    readonly ICompiler compiler = (ICompiler)New("73e22d93-e6ce-47f3-b5bf-f0664f39c1b0", typeof(ICompiler));
    readonly ILibrary library = (ILibrary)New("6245d6af-66e0-48fd-80b4-4d271796748c", typeof(ILibrary));
    readonly IAssembler assembler = (IAssembler)New("d728db68-f903-4f80-94cd-dccf76ec7151", typeof(IAssembler));
    readonly IValidator validator = (IValidator)New("8ca3e215-f728-4cf3-8cdd-88af917587a1", typeof(IValidator));
    static void Free(object o) { if (o != null) Marshal.ReleaseComObject(o); }
    static byte[] Bytes(IBlob b) { byte[] r = new byte[(int)b.Size()]; Marshal.Copy(b.At(), r, 0, r.Length); return r; }
    IBlob Blob(byte[] b, uint page) {
        GCHandle h = GCHandle.Alloc(b, GCHandleType.Pinned);
        try { IBlob o; Check(library.Copy(h.AddrOfPinnedObject(), (uint)b.Length, page, out o), "a copy"); return o; } finally { h.Free(); }
    }
    static void Check(int e, string what) { if (e != 0) throw new Exception(what + ": 0x" + e.ToString("x8")); }
    static IBlob Good(IResult r, string what) {
        int s; Check(r.Status(out s), what);
        if (s != 0) { IBlob e; r.Errors(out e); string w = e == null ? "" : Encoding.UTF8.GetString(Bytes(e)); throw new Exception(what + ": " + w.Trim('\0', '\n', ' ')); }
        IBlob b; r.Result(out b); return b;
    }
    public string Text(byte[] container) {
        IBlob s = Blob(container, 0), t = null;
        try { Check(compiler.Disassemble(s, out t), "disassembling"); return Encoding.UTF8.GetString(Bytes(t)); } finally { Free(t); Free(s); }
    }
    /// The signed container of a text. An error where Microsoft's validator refuses it.
    public byte[] Container(string text) {
        IBlob s = Blob(Encoding.UTF8.GetBytes(text), 65001), c = null; IResult r = null, v = null;
        try {
            Check(assembler.Assemble(s, out r), "assembling"); c = Good(r, "assembling");
            Check(validator.Validate(c, 1, out v), "validating"); Good(v, "validating"); // (1: signs it where it lies)
            return Bytes(c);
        } finally { Free(v); Free(c); Free(r); Free(s); }
    }
}

/// render.pack, mapped and only read.
public sealed class Pack : IDisposable {
    struct Entry { public long At; public int Bindings, Code; }
    readonly MemoryMappedFile file; readonly MemoryMappedViewAccessor view;
    readonly Dictionary<string, Entry> all = new Dictionary<string, Entry>();
    public Pack(string path) {
        file = MemoryMappedFile.CreateFromFile(new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete), null, 0, MemoryMappedFileAccess.Read, null, HandleInheritability.None, false);
        view = file.CreateViewAccessor(0, 0, MemoryMappedFileAccess.Read);
        if (view.ReadUInt64(0) != 0x3252454C54535548UL) throw new Exception(path + " is no pack of programs");
        uint n = view.ReadUInt32(8);
        for (long e = 16, end = 16 + 56L * n; e < end; e += 56) {
            Entry x; x.Code = view.ReadInt32(e + 12); x.At = view.ReadInt64(e + 16); x.Bindings = view.ReadInt32(e + 48);
            all[Key(view.ReadUInt64(e), view.ReadByte(e + 8), view.ReadByte(e + 9))] = x;
        }
    }
    static string Key(ulong hash, int stage, int form) { return hash.ToString("x16") + "." + stage + "." + form; }
    public byte[] Code(ulong hash, int stage, int form) {
        Entry e; if (!all.TryGetValue(Key(hash, stage, form), out e)) return null;
        byte[] b = new byte[e.Code]; view.ReadArray(e.At + e.Bindings, b, 0, b.Length); return b;
    }
    /// What says how the program binds, by its hash; none where the pack has it not.
    public string Binds(ulong hash, int stage) {
        Entry e; if (!all.TryGetValue(Key(hash, stage, 0), out e)) return null;
        byte[] b = new byte[e.Bindings]; view.ReadArray(e.At, b, 0, b.Length); using (SHA256 s = SHA256.Create()) return Plain.Hex(s.ComputeHash(b), 8);
    }
    /// (For our own tests: this pack as another one would be. "hash.stage.form" is not there, "hash.stage.form=form" is another's.)
    public void As(string[] lines) {
        foreach (string l in lines) { string[] w = l.Split('='); Entry e; if (w.Length == 2 && all.TryGetValue(w[0].Substring(0, w[0].LastIndexOf('.') + 1) + w[1], out e)) all[w[0]] = e; else all.Remove(w[0]); }
    }
    public void Dispose() { view.Dispose(); file.Dispose(); }
}

/// A program's text without what the assembler passes over, a line an entry.
public static class Plain {
    /// Comments go (the names of unnamed blocks, which count as values, stay), and what is empty then.
    public static List<string> Of(string text) {
        List<string> o = new List<string>();
        foreach (string raw in text.Split('\n')) {
            string l = raw.TrimEnd('\r', ' ', '\0');
            if (l.StartsWith("; <label>:")) { int k = 10; while (k < l.Length && l[k] >= '0' && l[k] <= '9') k++; o.Add(l.Substring(0, k)); continue; }
            bool quoted = false; int cut = l.Length;
            for (int i = 0; i < l.Length; i++) { if (l[i] == '"') quoted = !quoted; else if (l[i] == ';' && !quoted) { cut = i; break; } }
            l = l.Substring(0, cut).TrimEnd();
            if (l.Length != 0) o.Add(l);
        }
        return Numbered(o);
    }
    static bool Part(char c) { return c < 128 && (char.IsLetterOrDigit(c) || c == '.' || c == '_' || c == '-' || c == '$'); }
    /// The same with every value and block of a function under its number, as the assembler counts them, whatever name it had. (Names do nothing.)
    static List<string> Numbered(List<string> l) {
        List<string> o = new List<string>(l.Count);
        for (int i = 0; i < l.Count; i++) {
            if (!l[i].StartsWith("define ")) { o.Add(l[i]); continue; }
            int end = i + 1; while (end < l.Count && l[end] != "}") end++;
            Dictionary<string, string> now = new Dictionary<string, string>(); int n = 0; string head = l[i]; bool quoted = false;
            for (int at = head.IndexOf('('); at >= 0 && at < head.Length; at++) {
                if (head[at] == '"') quoted = !quoted; if (quoted || head[at] != '%') continue;
                int e = at + 1; while (e < head.Length && Part(head[e])) e++;
                if (e < head.Length && (head[e] == ',' || head[e] == ')') && head[at - 1] == ' ' && head[at - 2] != ',') now[head.Substring(at + 1, e - at - 1)] = (n++).ToString();
                at = e - 1;
            }
            int entry = n++; bool first = true;
            for (int k = i + 1; k < end; k++) {
                string x = l[k]; string label = x.StartsWith("; <label>:") ? x.Substring(10) : x[0] != ' ' && x.EndsWith(":") ? x.Substring(0, x.Length - 1) : null;
                if (label != null) { now[label] = first ? entry.ToString() : (n++).ToString(); first = false; continue; }
                first = false; int s = 0; while (x[s] == ' ') s++;
                if (x[s] != '%') continue;
                int e = s + 1; while (e < x.Length && Part(x[e])) e++;
                if (string.CompareOrdinal(x, e, " = ", 0, 3) == 0) now[x.Substring(s + 1, e - s - 1)] = (n++).ToString();
            }
            o.Add(Renamed(head, now));
            for (int k = i + 1; k < end; k++) {
                string x = l[k], label = x.StartsWith("; <label>:") ? x.Substring(10) : x[0] != ' ' && x.EndsWith(":") ? x.Substring(0, x.Length - 1) : null;
                if (label == null) o.Add(Renamed(x, now)); else if (k > i + 1) o.Add("; <label>:" + now[label]);
            }
            i = end - 1;
        }
        return o;
    }
    static string Renamed(string l, Dictionary<string, string> now) {
        StringBuilder s = null; int done = 0; bool quoted = false;
        for (int i = 0; i < l.Length; i++) {
            if (l[i] == '"') quoted = !quoted; if (quoted || l[i] != '%') continue;
            int e = i + 1; while (e < l.Length && Part(l[e])) e++;
            string v; if (e > i + 1 && now.TryGetValue(l.Substring(i + 1, e - i - 1), out v)) { if (s == null) s = new StringBuilder(); s.Append(l, done, i + 1 - done).Append(v); done = e; }
            i = e - 1;
        }
        return s == null ? l : s.Append(l, done, l.Length - done).ToString();
    }
    public static string Hash(List<string> lines) {
        using (SHA256 s = SHA256.Create()) return Hex(s.ComputeHash(Encoding.UTF8.GetBytes(string.Join("\n", lines))), 16);
    }
    public static string Hex(byte[] b, int n) { StringBuilder s = new StringBuilder(); for (int i = 0; i < n; i++) s.Append(b[i].ToString("x2")); return s.ToString(); }

    static bool Digit(char c) { return c >= '0' && c <= '9'; }
    /// Where the numbered names of a line are: place, length with the sign. (`%12`, `!3`, `#0`; not in quotes, not a part of a longer name.)
    public static List<int[]> Names(string l) {
        List<int[]> o = new List<int[]>();
        if (l.StartsWith("; <label>:")) return o;
        bool quoted = false;
        for (int i = 0; i < l.Length; i++) {
            char c = l[i];
            if (c == '"') { quoted = !quoted; continue; }
            if (quoted || (c != '%' && c != '!' && c != '#')) continue;
            int k = i + 1; while (k < l.Length && Digit(l[k])) k++;
            if (k == i + 1) continue;
            if (k < l.Length && (char.IsLetter(l[k]) || l[k] == '.' || l[k] == '_' || l[k] == '-' || l[k] == '$')) { i = k; continue; }
            o.Add(new int[] { i, k - i }); i = k - 1;
        }
        return o;
    }
    /// The numbered name a line gives (its sign alone in `sign`), or null.
    public static string Gives(string l, out char sign) {
        sign = ' ';
        if (l.StartsWith("; <label>:")) { sign = '%'; return "%" + l.Substring(10); }
        if (l.StartsWith("attributes #")) { int e = l.IndexOf(' ', 11); sign = '#'; return e < 0 ? null : l.Substring(11, e - 11); }
        int s = 0; while (s < l.Length && l[s] == ' ') s++;
        if (s >= l.Length || (l[s] != '%' && l[s] != '!')) return null;
        int k = s + 1; while (k < l.Length && Digit(l[k])) k++;
        if (k == s + 1 || string.CompareOrdinal(l, k, " = ", 0, 3) != 0) return null;
        sign = l[s]; return l.Substring(s, k - s);
    }
}

/// The changes of one program: what of the text it starts from stays, and what of ours comes in between.
///   = a n        n lines from line a on
///   ~ a k:x ..   line a, but its k-th numbered name is x
///   * a k:x ..   one line more like line a, with these names: counted with ours (nothing that stands in the pack's text is written out)
///   + text       a line of ours
/// A numbered name of ours is %<a (what line a gives) or %>k (what the k-th of `*` and `+` gives). All are numbered anew at the end, so a line more
/// does not change every line behind it.
public static class Edit {
    struct Line { public string Text; public int From; public List<string> Names; public int Own; }
    public static List<string> Apply(List<string> old, List<string> ops) {
        List<Line> o = new List<Line>(); int own = 0;
        foreach (string op in ops) {
            if (op.StartsWith("= ")) {
                string[] w = op.Split(' '); int a = int.Parse(w[1]), n = int.Parse(w[2]);
                for (int i = a; i < a + n; i++) o.Add(new Line { Text = old[i], From = i, Own = -1 });
            } else if (op.StartsWith("~ ") || op.StartsWith("* ")) {
                string[] w = op.Split(' '); int a = int.Parse(w[1]);
                List<string> names = new List<string>(); for (int k = Plain.Names(old[a]).Count; k > 0; k--) names.Add(null);
                for (int k = 2; k < w.Length; k++) { int c = w[k].IndexOf(':'); names[int.Parse(w[k].Substring(0, c))] = w[k].Substring(c + 1); }
                o.Add(new Line { Text = old[a], From = a, Names = names, Own = op[0] == '*' ? own++ : -1 });
            } else o.Add(new Line { Text = op.Substring(2), From = -1, Own = own++ });
        }
        // What each name of the old text is given by: of a value, in its function.
        int[] scopes; Dictionary<string, int> givers = Givers(old, out scopes);
        // The new numbers.
        Dictionary<int, string> ofOld = new Dictionary<int, string>(), ofOwn = new Dictionary<int, string>();
        int value = 0, meta = 0, attribute = 0; bool begun = false;
        string[] gives = new string[o.Count];
        for (int i = 0; i < o.Count; i++) {
            string l = o[i].Text; char sign;
            if (l.StartsWith("define ")) { value = 1 + Arguments(l); begun = true; continue; }
            if (begun && l.EndsWith(":") && l[0] != ' ' && l[0] != ';') value--;
            begun = false;
            string g = o[i].From >= 0 ? Plain.Gives(l, out sign) : OwnGives(l, out sign);
            if (g == null) continue;
            string now = sign + (sign == '%' ? value++ : sign == '!' ? meta++ : attribute++).ToString();
            gives[i] = now;
            if (o[i].Own < 0) { if (!ofOld.ContainsKey(o[i].From)) ofOld[o[i].From] = now; } else ofOwn[o[i].Own] = now;
        }
        List<string> to = new List<string>(o.Count);
        for (int i = 0; i < o.Count; i++) {
            Line x = o[i]; string l = x.Text;
            if (l.StartsWith("; <label>:")) { to.Add("; <label>:" + gives[i].Substring(1)); continue; }
            StringBuilder s = new StringBuilder(); int done = 0; bool first = gives[i] != null;
            if (x.From >= 0) {
                List<int[]> names = Plain.Names(l);
                for (int k = 0; k < names.Count; k++) {
                    int at = names[k][0], n = names[k][1]; string was = l.Substring(at, n), now = was;
                    if (first && k == 0) now = gives[i];
                    else if (x.Names != null && x.Names[k] != null) now = Resolve(x.Names[k], ofOld, ofOwn);
                    else { int g; if (givers.TryGetValue(Scoped(was, scopes[x.From]), out g)) { string v; if (!ofOld.TryGetValue(g, out v)) throw new Exception("a name of a line that is gone"); now = v; } }
                    s.Append(l, done, at - done).Append(now); done = at + n;
                }
            } else {
                for (int at = 0; at + 1 < l.Length; at++) {
                    if ((l[at] != '%' && l[at] != '!' && l[at] != '#') || (l[at + 1] != '<' && l[at + 1] != '>' && l[at + 1] != '=')) continue;
                    int e = at + 2; while (e < l.Length && l[e] >= '0' && l[e] <= '9') e++;
                    s.Append(l, done, at - done).Append(l[at + 1] == '=' ? gives[i] : Resolve(l.Substring(at, e - at), ofOld, ofOwn)); done = e; at = e - 1;
                }
            }
            to.Add(s.Append(l, done, l.Length - done).ToString());
        }
        return to;
    }
    static string Resolve(string x, Dictionary<int, string> ofOld, Dictionary<int, string> ofOwn) {
        if (x.Length > 2 && (x[1] == '<' || x[1] == '>')) { string v; if (!(x[1] == '<' ? ofOld : ofOwn).TryGetValue(int.Parse(x.Substring(2)), out v)) throw new Exception("a name nobody gives"); return v; }
        return x;
    }
    static string OwnGives(string l, out char sign) {
        sign = ' '; if (l == "; <label>:") { sign = '%'; return l; }
        int s = 0; while (s < l.Length && l[s] == ' ') s++;
        if (l.StartsWith("attributes #=")) { sign = '#'; return l; }
        if (s + 1 < l.Length && l[s + 1] == '=' && (l[s] == '%' || l[s] == '!')) { sign = l[s]; return l; }
        return null;
    }
    static int Arguments(string define) { int n = 0; foreach (int[] x in Plain.Names(define)) if (define[x[0]] == '%') n++; return n; }
    static string Scoped(string name, int scope) { return name[0] == '%' ? scope + name : name; }
    static Dictionary<string, int> Givers(List<string> l, out int[] scopes) {
        Dictionary<string, int> o = new Dictionary<string, int>(); scopes = new int[l.Count]; int scope = 0;
        for (int i = 0; i < l.Count; i++) {
            if (l[i].StartsWith("define ")) scope++;
            scopes[i] = scope; char sign; string g = Plain.Gives(l[i], out sign); if (g != null) o[Scoped(g, scope)] = i;
        }
        return o;
    }
}

public static class Work {
    static readonly object say = new object();
    static void Threads(int n, int items, Action<Dxc, int> each) {
        int next = -1; List<Thread> all = new List<Thread>(); Exception bad = null;
        for (int t = 0; t < n; t++) {
            Thread h = new Thread(delegate() {
                try { Dxc d = new Dxc(); for (int i; (i = Interlocked.Increment(ref next)) < items; ) each(d, i); } catch (Exception e) { lock (say) bad = e; }
            }, 64 << 20);
            h.SetApartmentState(ApartmentState.MTA); h.Priority = ThreadPriority.BelowNormal; h.Start(); all.Add(h);
        }
        foreach (Thread h in all) h.Join();
        if (bad != null) throw bad;
    }
    static ulong H(string s) { return ulong.Parse(s, System.Globalization.NumberStyles.HexNumber); }

    /// (Ours: the texts the changes are made of. `wants`: "<to file> <hash.stage.form | file>".)
    public static string Texts(string dll, string pack, string[] wants, string folder, int threads) {
        Dxc.Load(dll); int bad = 0;
        using (Pack p = new Pack(pack)) Threads(threads, wants.Length, delegate(Dxc d, int i) {
            string[] w = wants[i].Split('|'); byte[] c;
            if (w[1].EndsWith(".dxil")) c = File.ReadAllBytes(w[1]);
            else { string[] k = w[1].Split('.'); c = p.Code(H(k[0]), int.Parse(k[1]), int.Parse(k[2])); }
            try { File.WriteAllText(Path.Combine(folder, w[0]), Plain.Hex(Part(c, 4), 16) + "\n" + string.Join("\n", Plain.Of(d.Text(c))), new UTF8Encoding(false)); }
            catch (Exception e) { Interlocked.Increment(ref bad); lock (say) Console.WriteLine(wants[i] + ": " + e.Message); }
        });
        return wants.Length + " texts, " + bad + " failed";
    }
    static string HashOf(string file) { return file.Substring(file.StartsWith("tune/") ? 5 : 0, 16); }
    /// `l` with the digest in the place of {a file of ours} or {hash.stage/hash of the text}: once for each program of the pack that has this text.
    static List<string> Filled(string l, Pack p, Dxc d, Dictionary<string, string> digests) {
        List<string> o = new List<string>(); int a = l.IndexOf('{'), e = l.IndexOf('}'); if (a < 0) { o.Add(l); return o; }
        string key = l.Substring(a + 1, e - a - 1), digest; int of = key.IndexOf('/'); List<string> found = new List<string>();
        if (of < 0) { lock (say) if (digests.TryGetValue(key, out digest)) found.Add(digest); }
        else {
            string[] k = key.Substring(0, of).Split('.');
            foreach (int form in new int[] { 0, 83, 3, 84, 82 }) {
                byte[] c = p.Code(H(k[0]), int.Parse(k[1]), form); if (c == null) continue;
                digest = Plain.Hex(Part(c, 4), 16); if (!found.Contains(digest) && Plain.Hash(Plain.Of(d.Text(c))) == key.Substring(of + 1)) found.Add(digest);
            }
        }
        foreach (string f in found) o.Add(l.Substring(0, a) + f + l.Substring(e + 1));
        return o;
    }
    static byte[] Part(byte[] c, int at) { byte[] o = new byte[16]; Array.Copy(c, at, o, 0, 16); return o; }

    sealed class Program { public string File; public List<string[]> From = new List<string[]>(); public string Hash, Binds; public int Stage; public List<List<string>> Ops = new List<List<string>>(); }
    sealed class Beside { public string File; public List<string> Lines = new List<string>(); }

    /// Makes the programs. Returned: a line of numbers; `log` gets a line for each that is left out.
    public static string Make(string dll, string pack, string edits, string to, string against, string[] likeAnother, int threads, List<string> log) {
        System.Diagnostics.Stopwatch clock = System.Diagnostics.Stopwatch.StartNew();
        Dxc.Load(dll); if (against == "") against = null;
        SortedDictionary<string, List<Program>> groups = new SortedDictionary<string, List<Program>>(StringComparer.Ordinal); List<Beside> beside = new List<Beside>();
        List<string> ops = null, lines = null; Program last = null;
        foreach (string l in File.ReadLines(edits)) {
            if (l.Length == 0 || l[0] == '/') continue;
            if (l.StartsWith("program ")) {
                string[] w = l.Split(' '); last = new Program { File = w[1], Hash = w[2], Stage = int.Parse(w[3]), Binds = w[4] }; ops = null; lines = null;
                List<Program> g; if (!groups.TryGetValue(HashOf(w[1]), out g)) groups[HashOf(w[1])] = g = new List<Program>(); g.Add(last);
            } else if (l.StartsWith("from ")) { last.From.Add(l.Split(' ')); last.Ops.Add(ops = new List<string>()); }
            else if (l.StartsWith("beside ")) { Beside b = new Beside { File = l.Substring(7) }; beside.Add(b); lines = b.Lines; ops = null; }
            else if (ops != null) ops.Add(l); else if (lines != null) lines.Add(l);
        }
        Directory.CreateDirectory(to);
        List<List<Program>> all = new List<List<Program>>(groups.Values);
        all.Sort(delegate(List<Program> a, List<Program> b) { return b.Count.CompareTo(a.Count); });
        Dictionary<string, string> digests = new Dictionary<string, string>();
        int notes = 0, made = 0, left = 0, same = 0, alike = 0, other = 0, none = 0;
        using (Pack p = new Pack(pack)) {
            if (likeAnother != null) p.As(likeAnother);
            Threads(threads, all.Count, delegate(Dxc d, int i) {
                Dictionary<string, List<string>> texts = new Dictionary<string, List<string>>(); Dictionary<string, string> hashes = new Dictionary<string, string>(); string hash = HashOf(all[i][0].File);
                foreach (Program x in all[i]) {
                    string why = "the pack has no program it is made from";
                    try {
                        List<string> now = null; string binds = p.Binds(H(hash), x.Stage);
                        // (It runs with the bindings of the pack's own program: where those are others it would read the wrong things.)
                        if (binds != null && binds != x.Binds) { Interlocked.Increment(ref left); lock (say) log.Add(x.File + ": left out, the pack's own binds something else"); continue; }
                        for (int f = 0; f < x.From.Count && now == null; f++) {
                            // from <hash of the text> <where: files of ours, or stage.form>, one of which has to have that text
                            foreach (string where in x.From[f][2].Split(',')) {
                                List<string> old; string of;
                                if (!texts.TryGetValue(where, out old) && !where.EndsWith(".dxil")) {
                                    string[] k = where.Split('.'); byte[] c = p.Code(H(hash), int.Parse(k[0]), int.Parse(k[1]));
                                    if (c != null) { old = Plain.Of(d.Text(c)); hashes[where] = Plain.Hash(old); }
                                    texts[where] = old;
                                }
                                if (old == null) continue;
                                if (!hashes.TryGetValue(where, out of) || of != x.From[f][1]) { why = "the pack's own is another text than the one it was made from"; continue; }
                                now = Edit.Apply(old, x.Ops[f]);
                                if (Plain.Hash(now) != x.Hash) { now = null; why = "the changes do not give what they should"; continue; }
                                break;
                            }
                        }
                        if (now == null) { Interlocked.Increment(ref left); lock (say) log.Add(x.File + ": left out, " + why); continue; }
                        byte[] code = d.Container(string.Join("\n", now) + "\n"); texts[x.File] = now; hashes[x.File] = x.Hash;
                        string named = x.File; lock (say) digests[x.File] = Plain.Hex(Part(code, 4), 16); if (named.IndexOf('{') >= 0) { List<string> n = Filled(named, p, d, digests); if (n.Count == 0) throw new Exception("what it stands in for is not there"); named = n[0]; }
                        string name = Path.Combine(to, named.Replace('/', '\\')); Directory.CreateDirectory(Path.GetDirectoryName(name));
                        File.WriteAllBytes(name + ".new", code); if (File.Exists(name)) File.Delete(name); File.Move(name + ".new", name);
                        Interlocked.Increment(ref made);
                        if (against == null) continue;
                        string ours = Path.Combine(against, x.File);
                        if (x.File.StartsWith("tune/")) { string[] f = Directory.GetFiles(Path.Combine(against, "tune"), hash + ".*" + x.File.Substring(x.File.IndexOf('}') + 1)); if (f.Length == 1) ours = f[0]; }
                        if (!File.Exists(ours)) { Interlocked.Increment(ref none); continue; }
                        byte[] b = File.ReadAllBytes(ours); bool eq = b.Length == code.Length; for (int k = 0; eq && k < b.Length; k++) eq = b[k] == code[k];
                        if (eq) Interlocked.Increment(ref same);
                        else if (string.Join("\n", Plain.Of(d.Text(code))) == string.Join("\n", Plain.Of(d.Text(b)))) { Interlocked.Increment(ref alike); lock (say) log.Add(x.File + ": the same text in other bytes"); }
                        else { Interlocked.Increment(ref other); lock (say) log.Add(x.File + ": ANOTHER TEXT than ours"); }
                    } catch (Exception e) { Interlocked.Increment(ref left); lock (say) log.Add(x.File + ": left out, " + e.Message.Replace('\n', ' ')); }
                }
            });
            // What says of which code a program was made names it by its digest, which is another one here where the bytes are. (Only of the very text.)
            Threads(threads, beside.Count, delegate(Dxc d, int i) {
                List<string> o = new List<string>();
                foreach (string l in beside[i].Lines) o.AddRange(Filled(l, p, d, digests));
                if (o.Count == 0) { lock (say) log.Add(beside[i].File + ": left out, what it is about is not there"); return; }
                File.WriteAllText(Path.Combine(to, beside[i].File), string.Join("\n", o) + "\n"); Interlocked.Increment(ref notes);
            });
        }
        log.Sort(StringComparer.Ordinal);
        string end = made + " programs made, " + left + " left out, " + notes + " files beside them, " + (clock.ElapsedMilliseconds / 1000.0).ToString("0.0") + " s";
        return against == null ? end : end + "; against ours: " + same + " the same bytes, " + alike + " the same text in other bytes, " + other + " another text, " + none + " we have not";
    }
}
}
