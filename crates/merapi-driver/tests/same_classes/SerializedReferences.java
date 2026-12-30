import java.io.*; import java.util.function.*;
public class SerializedReferences { interface S extends Supplier<String>, Serializable { } static abstract class K { public abstract String m(); } interface I { default String m() { return "I"; } } interface J { String m(); } interface N { String m(); }
 static abstract class A extends K implements I { } static abstract class A2 implements J, N { } static abstract class A3 implements N, J { } interface F extends N, J { }
 static class Im extends A implements Serializable { public String m() { return "ok"; } } static class Im2 extends A2 implements Serializable { public String m() { return "ok2"; } }
 static S a(A x) { return x::m; } static S b(A2 x) { return x::m; } static S c(A3 x) { return x::m; } static S d(F x) { return x::m; }
 public static void main(String[] a) throws Exception { if (a[0].equals("w")) try (var o = new ObjectOutputStream(new FileOutputStream(a[1]))) { o.writeObject(a(new Im())); o.writeObject(b(new Im2())); }
  else try (var i = new ObjectInputStream(new FileInputStream(a[1]))) { for (int k = 0; k < 2; k++) try { System.out.print(((S) i.readObject()).get() + " "); } catch (Exception e) { System.out.print("!" + e.getClass().getSimpleName() + " "); } } } }
