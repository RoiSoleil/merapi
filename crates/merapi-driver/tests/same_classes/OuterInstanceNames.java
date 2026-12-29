import java.util.function.*;
public class OuterInstanceNames { interface S { }
 static Object o = new Object() { int v; class In { Object q = new Object() { int z = v; }; } };
 static { Object s = new Object() { int v; class In { Object q = new Object() { int z = v; }; } }; }
 int w; OuterInstanceNames(Object s) { } OuterInstanceNames() { this(new Object() { int v; class In { int t; Object q = new Object() { int z = v + t; }; } }); }
 OuterInstanceNames(int i) { this((Supplier<Object>) () -> new Object() { int v; Object q = new Object() { int z = v; }; }); }
 class Inner extends OuterInstanceNames { Inner() { super(new Object() { int v; Object q = new Object() { int z = v; }; }); }
   Inner(long j) { super(new Object() { int v; Object q = new Object() { int z = v; }; }); } }
 static void st() { class L { int v; class M { int z = v; Object q = new Object() { int p = z + v; }; } } Object n = new Object() { int v; Object q = new Object() { int z = v; }; }; }
 void ins() { class L { int v; class M { int z = v; Object q = new Object() { int p = z + v; }; } } Object n = new Object() { int v; Object q = new Object() { int z = v + w; }; }; }
 interface I { int k = 1; Object f = new Object() { int v; Object q = new Object() { int z = v; }; }; default void d() { new Object() { int v; Object q = new Object() { int z = v; }; }; } }
 enum E { A { int v; Object q = new Object() { int z = v; }; }; }
 static class X { Object f = new Object() { int this$1; int v; Object q = new Object() { int z = v; int this$1; }; }; }
 class Taken { String this$0; Taken() { Runnable r = () -> w++; } class Deep { int this$1, this$1$; } }
 public static void main(String[] a) { } }
